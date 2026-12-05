//! Portable playback track picker rows and focus.

use crate::i18n::Language;
use crate::tracks::{entries_in, link_label_in, links};
use iptv_core::tracks::Kind as Track;

/// A track chooser row's identity, which keeps the focus on it while the
/// tracks change: the value it sets, or the chooser a link opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrackRow {
    Sets(String),
    Opens(Track),
}

pub fn track_rows(tracks: &iptv_core::tracks::Tracks, kind: Track) -> Vec<TrackRow> {
    let own = entries_in(tracks, kind, &crate::i18n::LANGUAGES[0]).len();
    (0..own)
        .map(|i| TrackRow::Sets(tracks.pick(kind, i).unwrap_or_default()))
        .chain(links(tracks, kind).into_iter().map(TrackRow::Opens))
        .collect()
}

/// A track chooser's rows: its own entries, then its links.
pub fn track_labels(
    tracks: &iptv_core::tracks::Tracks,
    kind: Track,
    language: &Language,
) -> Vec<String> {
    let mut labels = entries_in(tracks, kind, language);
    labels.extend(
        links(tracks, kind)
            .into_iter()
            .map(|other| link_label_in(tracks, other, language)),
    );
    labels
}

#[cfg(test)]
mod tests {
    use super::*;
    use iptv_core::tracks::{AudioTrack, TextTrack, Tracks};

    fn text(id: &str, language: &str) -> TextTrack {
        TextTrack {
            id: id.into(),
            language: language.into(),
            ..TextTrack::default()
        }
    }

    #[test]
    fn subtitle_placeholders_and_links_follow_the_track_report() {
        let english = &crate::i18n::LANGUAGES[0];
        assert_eq!(
            track_labels(&Tracks::default(), Track::Text, english),
            ["No subtitles available"]
        );
        let mut tracks = Tracks {
            audio: ["a1", "a2"]
                .map(|id| AudioTrack {
                    id: id.into(),
                    ..AudioTrack::default()
                })
                .to_vec(),
            selected_audio: Some("a2".into()),
            ..Tracks::default()
        };
        assert_eq!(
            track_labels(&tracks, Track::Text, english),
            ["No subtitles available", "Audio"]
        );
        assert_eq!(
            track_rows(&tracks, Track::Text),
            [TrackRow::Sets("off".into()), TrackRow::Opens(Track::Audio)]
        );
        tracks.text.push(text("t1", "eng"));
        assert_eq!(
            track_labels(&tracks, Track::Text, english),
            ["Off", "English", "Audio"]
        );
        assert_eq!(
            track_rows(&tracks, Track::Text),
            [
                TrackRow::Sets("off".into()),
                TrackRow::Sets("t1".into()),
                TrackRow::Opens(Track::Audio)
            ]
        );
        assert_eq!(
            track_rows(&tracks, Track::Audio),
            [TrackRow::Sets("a1".into()), TrackRow::Sets("a2".into())]
        );
        assert_eq!(tracks.selected_entry(Track::Audio), 1);
    }

    #[test]
    fn late_tracks_update_selection_and_keep_the_focused_link_until_it_disappears() {
        use crate::player_options::Chooser;

        let mut tracks = Tracks::default();
        let mut rows = track_rows(&tracks, Track::Text);
        let mut chooser = Chooser::new(rows.len(), tracks.selected_entry(Track::Text));
        tracks.audio = ["a1", "a2"]
            .map(|id| AudioTrack {
                id: id.into(),
                ..AudioTrack::default()
            })
            .to_vec();
        tracks.text = vec![text("t1", "eng")];
        let late_rows = track_rows(&tracks, Track::Text);
        chooser.replace_choices(&rows, &late_rows, tracks.selected_entry(Track::Text));
        assert_eq!((chooser.len, chooser.focus, chooser.selected), (3, 0, 0));
        assert_eq!(late_rows[2], TrackRow::Opens(Track::Audio));
        chooser.move_focus(2);

        tracks.text.insert(0, text("t2", "ger"));
        rows = track_rows(&tracks, Track::Text);
        chooser.replace_choices(&late_rows, &rows, tracks.selected_entry(Track::Text));
        assert_eq!(chooser.focus, 3);
        assert_eq!(rows[chooser.focus], TrackRow::Opens(Track::Audio));

        tracks.audio.clear();
        tracks.text = vec![text("t2", "ger")];
        tracks.selected_text = Some("t2".into());
        let rows_without_link = track_rows(&tracks, Track::Text);
        chooser.replace_choices(
            &rows,
            &rows_without_link,
            tracks.selected_entry(Track::Text),
        );
        assert_eq!((chooser.len, chooser.focus, chooser.selected), (2, 1, 1));
    }
}
