# B1 picker crossing budget

The twelve approved departures and four added chooser hooks remove **eight**
credited crossings. The approved raw counting basis is 29 → 21, below the
cap of 23. The canonical scanner measures the playback-family part of the
chooser at 17 → 8 and the complete chooser at 40 → 28. The canonical
playback-family delta also includes the zero-credit move of the More window.
The three Shared picture operations move intact, and
`channel_identity_json` changes port owner (M4).

| Reverse playback → chooser | `playback/` | Playback's root files | Sum | Distinct |
| --- | ---: | ---: | ---: | ---: |
| Gate 0 | 3 | 7 | 10 | 8 |
| B1 | 4 | 5 | 9 | 8 |

`playback-to-chooser.tsv` reports the caller files. These are the distinct
operations and their B1 callers, using paths under `crates/iptv-app/src/`.

| Operation | `playback/` caller | Playback root caller |
| --- | --- | --- |
| `close` | `playback/pip.rs:263` | `root/panels.rs:272`, `root/play_bar.rs:491` |
| `close_silent` | `playback/player_windows.rs:197` | — |
| `is_any_open` | — | `root/play_bar.rs:369,392` |
| `is_any_open_untracked` | — | `root/panels.rs:271` |
| `open` | `playback/player_keys.rs:136,278` keeps History | — |
| `open_kind` | — | `root/play_bar.rs:103,107` |
| `open_kind_untracked` | — | `root/play_bar.rs:490` |
| `open_presented` | `playback/picker.rs:175,243`, via `wiring/navigation.rs:73` | — |

Gate 0's play-bar callers also opened selectors through `open` and opened
More through `open_more` (`root/play_bar.rs:503–545`). The neutral
`open_presented` replaces that one reverse identity and moves its callers
into `playback/`. Playback's History calls still account for `open`.

## Pair ceilings

This table lists the measured directions with changed rows. The Gate 0 caps
were set before B1's crossings were traced. One-for-one replacements and
transfers are named in `round-two-pair-changes.tsv`.

| Consumer → owner | Gate start | Gate cap | B1 actual | B1 cap adjustment |
| --- | ---: | ---: | ---: | --- |
| chooser → media | 6 | 0 | 0 | Six reads and commands move to playback |
| chooser → play_bar | 6 | 3 | 2 | Also transfers the More window argument at zero credit |
| chooser → playback | 2 | 4 | 4 | Two old operations leave and four hooks arrive |
| chooser → player | 3 | 2 | 2 | The picture identity read moves to playback |
| chooser → shared | 5 | 2 | 2 | Three picture operations move to playback |
| play_bar → chooser | 2 | 2 | 1 | The original window argument now goes to playback |
| play_bar → playback | 21 | 21 | 23 | Add `activate::target_window` and `picker::is_for` for the window argument and the now-private picker kind |
| playback → chooser | 3 | 3 | 4 | Add `open_presented` in `playback/`. Including the root callers, `open_presented` replaces `open_more`, leaving the approved eight distinct |
| playback → play_bar | 10 | 10 | 13 | Add the three More routes moved from chooser: `activate`, `label`, `overflow` |
| playback → shared | 10 | 13 | 13 | Add the three transferred picture operations |
| shell → chooser | 9 | 9 | 8 | Remove `sync_tracks` |
| shell → playback | 41 | 41 | 41 | Replace `Stream::tracks` with `picker::Picker::new` |

Gate 0's post-#641 baseline contains 1,311 crossings. B1 removes 19 scanner
rows and adds 14 for a total of 1,306. The approved B1 net is narrower: only
the twelve approved departures and the four hosted hooks earn removal credit.

## Credited departures

Paths below are under `crates/iptv-app/src/` unless specified. Left anchors refer
to the Gate 0 tree and right anchors refer to the B1 tree. The old routes are
callbacks from `root/chooser.rs` unless the table also identifies a pushed
value. A picker row's token now closes over its playback producer. The
chooser dispatches it after closing the open session.

| Old owner and operation | Producer before B1 | Playback consumer after B1 |
| --- | --- | --- |
| media `audible_volume` | `root/chooser.rs:55` | `playback/picker.rs:160–162,384–408`, initial focus and live checked row |
| media `set_volume` | `root/chooser.rs:56` | `playback/picker.rs:160–162`, invokes the same cast-first MediaStore command |
| media `delay_ms_untracked` | `root/chooser.rs:53` | `playback/picker.rs:164–165`, untracked selection at open |
| media `set_delay_ms` | `root/chooser.rs:54` | `playback/picker.rs:164–165`, MediaStore command |
| media `sleep_minutes_untracked` | `root/chooser.rs:51` | `playback/picker.rs:157`, untracked selection at open |
| media `set_sleep` | `root/chooser.rs:52` | `playback/picker.rs:157–159`, MediaStore command |
| playback `Stream::tracks` | `root/chooser.rs:45–49`, pushed by both `shell/app.rs:532–535,821–824` | `playback/picker.rs:114–123`, untracked open and tracked refresh from the same Stream |
| playback `media::choose` | `root/chooser.rs:50` | `playback/picker.rs:125–130` and `playback/media.rs:37–44`, selected value written to the bound Stream |
| player `PlaybackFacts::stream_key` | `root/chooser.rs:41`, `stores/chooser.rs:184–187` | `playback/picker.rs:102–105,138–145`, resolves the channel at open and again on pick |
| play_bar `label` | `root/chooser.rs:67` | `playback/picker.rs:237–240`, live labels from the existing play-bar workflow |
| play_bar `activate` | `root/chooser.rs:68–70` | `playback/picker.rs:237–240`, selected control and captured window go through existing play-bar dispatch |
| play_bar `overflow` | `root/chooser.rs:71` | `playback/picker.rs:218–230`, tracked width and controls while More is open |

## Four added chooser hooks

Each scanner route is a callback with owner `playback`, produced by
`playback/picker.rs:246–255`. Only the hosted session uses these hooks.

| Operation | Chooser route |
| --- | --- |
| `PresentedHooks::entries` | `stores/chooser.rs:423–425,690–704`, opens from the supplied rows and tracks refresh while open |
| `PresentedHooks::initial_focus` | `stores/chooser.rs:430–434`, reads focus once at open |
| `PresentedHooks::title` | `stores/chooser.rs:334–347`, resolves the current localized title |
| `PresentedHooks::pick` | `stores/chooser.rs:562–570,574–616`, dispatches the selected token for the same open session |

## Other changed routes

| Change | Route and evidence |
| --- | --- |
| chooser → shared `picture_for_channel_untracked` moves to playback → shared | `root/chooser.rs:25` callback becomes `playback/picker.rs:138–141` method route, for the same channel |
| chooser → shared `apply::SharedCommand::SetChannelPicture` moves to playback → shared | `root/chooser.rs:26–33` closure becomes `playback/picker.rs:145–149` command variant |
| chooser → shared `apply::SharedCommand::ApplyPictureToAll` moves to playback → shared | `root/chooser.rs:34–39` closure becomes `playback/picker.rs:150–153` command variant |
| chooser `channel_identity_json` → player `channel_identity_json` | `stores/chooser.rs:184–187` and `shell/ports/chooser.rs:36–45` move to `playback/picker.rs:102–105` and `shell/ports/picker.rs:12–21`. The same runtime schedule lookup and serialized content identity are on the playback port. |
| chooser → play_bar `open_more::window` and play_bar → chooser `activate::target_window` become play_bar → playback `activate::target_window` | `root/play_bar.rs:503–514` formerly gave the window to the chooser. At `root/play_bar.rs:500–510` it hands the original `WindowRef` to playback. The More token keeps it and returns it at `playback/picker.rs:215,236–240`. The two old scanner argument rows described the same window, with zero credited removals. |
| playback → chooser `open_presented` | `playback/picker.rs:172–179,243` opens the hosted session through `wiring/navigation.rs:73` and the generic entry at `root/chooser.rs:77–81`. It replaces the former `open_more` reverse identity, so the distinct count remains eight. |
| play_bar → playback `picker::is_for` | `root/play_bar.rs:99–105,490–495` asks playback to compare the open key because playback owns picker kind. The existing chooser `open_kind`/`open_kind_untracked` reads remain. |
| playback → play_bar `activate`, `label`, `overflow` | The three existing workflow routes are called from `playback/picker.rs:215–241` in place of chooser callbacks. `root/play_bar.rs:444–457` remains the label, layout and activation producer. |
| shell → chooser `sync_tracks` and shell → playback `Stream::tracks` become shell → playback `picker::Picker::new` | `shell/app.rs:532–535,821–824` formerly read each Stream and pushed its track snapshot. `shell/app.rs:532–537,822–827` now supplies the main or local Stream, PlaybackFacts and MediaStore to the same playback producer. The producer reads tracks only while its chooser is open. |

No disputed disposition occurs in the nine pairs this move changes. More's
existing play-bar activation continues to handle recording, multiview, cast,
and fullscreen requests. History, cast-ended, receivers, leave, missing
favorites, and the existing chooser touch notification remain chooser paths.

The former `iptv-presentation` chooser holder now contains generic hosted
session state. The portable track rows and labels move to
`iptv_presentation::playback_picker`. The six private playback kind keys and
picker-specific decisions are in `playback/picker.rs`. Both the main window and
a secondary window bind the same producer to their own streams and MediaStores.

The picker controller joins C3. Its window-owner lookup and root calls are
included in the unchanged C3 ceilings of four `Owner` parameters, 30 root
call sites and zero ambient service calls.
