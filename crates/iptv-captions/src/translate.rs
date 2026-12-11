// [INPUT]: depends on `serde` and Rust `std`.
// [OUTPUT]: exports `TimedWord`, `TranscriptSegment`, `Sentence`, `split_sentences`, `is_unspaced_text`, `guess_language`, and `TranslationCache`.
// [POS]: Earshot-ported sentence segmentation, 14-language script/word detector, and deduplicating incremental translation cache (`js/translation.js`).
// [PROTOCOL]: Update this header on change, then check GEMINI.md

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// A single timestamped word or CJK token emitted by ASR.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TimedWord {
    /// Token text.
    pub text: String,
    /// Start timestamp in seconds.
    pub start: f64,
    /// End timestamp in seconds.
    pub end: f64,
}

/// A transcript segment containing either full text or word-level timestamps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TranscriptSegment {
    /// Segment start time in seconds.
    pub start: f64,
    /// Segment end time in seconds.
    pub end: f64,
    /// Full segment text.
    pub text: String,
    /// Optional word-level alignments.
    #[serde(default)]
    pub words: Vec<TimedWord>,
}

/// A sentence unit extracted for incremental translation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sentence {
    /// Start timestamp in seconds.
    pub start: f64,
    /// End timestamp in seconds.
    pub end: f64,
    /// Normalized sentence text.
    pub text: String,
}

/// Returns `true` when `text` is predominantly written in unspaced CJK/Japanese/Thai scripts.
#[must_use]
pub fn is_unspaced_text(text: &str) -> bool {
    let mut non_space = 0usize;
    let mut unspaced = 0usize;
    for ch in text.chars() {
        if ch.is_whitespace() {
            continue;
        }
        non_space += 1;
        if matches!(
            ch as u32,
            0x3040..=0x30FF | 0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0x0E00..=0x0E7F
        ) {
            unspaced += 1;
        }
    }
    non_space > 0 && unspaced * 5 > non_space
}

fn ends_sentence(token: &str) -> bool {
    let trimmed = token.trim_end_matches(['"', '\'', '”', '’', ')', ']']);
    trimmed.ends_with(['.', '!', '?', '。', '！', '？', '…'])
}

/// Splits transcript segments into sentences using word timestamps when available.
#[must_use]
pub fn split_sentences(segments: &[TranscriptSegment]) -> Vec<Sentence> {
    let mut out = Vec::new();
    for seg in segments {
        if seg.words.is_empty() {
            let trimmed = seg.text.trim();
            if !trimmed.is_empty() {
                out.push(Sentence {
                    start: seg.start,
                    end: seg.end,
                    text: trimmed.to_owned(),
                });
            }
            continue;
        }

        let mut from = 0usize;
        for (idx, word) in seg.words.iter().enumerate() {
            let is_last = idx + 1 == seg.words.len();
            if ends_sentence(word.text.trim()) || is_last {
                let slice = &seg.words[from..=idx];
                let pieces: Vec<&str> = slice
                    .iter()
                    .map(|w| w.text.trim())
                    .filter(|s| !s.is_empty())
                    .collect();
                let joined_raw = pieces.concat();
                let text = if is_unspaced_text(&joined_raw) {
                    joined_raw
                } else {
                    pieces.join(" ")
                };
                if !text.is_empty() {
                    out.push(Sentence {
                        start: slice[0].start,
                        end: slice[slice.len() - 1].end,
                        text,
                    });
                }
                from = idx + 1;
            }
        }
    }
    out
}

const COMMON_WORDS: &[(&str, &[&str])] = &[
    (
        "en",
        &[
            "the", "and", "is", "that", "you", "of", "to", "it", "in", "what", "this", "i",
        ],
    ),
    (
        "de",
        &[
            "der", "die", "das", "und", "ist", "nicht", "ich", "sie", "es", "zu", "ein", "mit",
        ],
    ),
    (
        "es",
        &[
            "el", "la", "que", "de", "y", "los", "es", "en", "un", "por", "no", "se",
        ],
    ),
    (
        "fr",
        &[
            "le", "la", "les", "et", "est", "que", "de", "un", "une", "je", "pas", "vous",
        ],
    ),
    (
        "it",
        &[
            "il", "la", "che", "di", "e", "è", "non", "un", "per", "sono", "una", "del",
        ],
    ),
    (
        "nl",
        &[
            "de", "het", "een", "en", "is", "niet", "ik", "dat", "van", "je", "op", "zijn",
        ],
    ),
    (
        "pl",
        &[
            "nie", "to", "jest", "i", "w", "się", "na", "że", "z", "co", "jak", "ale",
        ],
    ),
    (
        "pt",
        &[
            "o", "a", "que", "de", "não", "é", "um", "uma", "os", "para", "com", "eu",
        ],
    ),
];

/// Guesses the ISO-639-1 language code of transcribed text (ported directly from Earshot `translation.js`).
#[must_use]
pub fn guess_language(text: &str) -> Option<&'static str> {
    let sample: String = text.chars().take(4000).collect();
    let total = sample.chars().filter(|c| !c.is_whitespace()).count();
    if total == 0 {
        return None;
    }

    let mut kana = 0usize;
    let mut hangul = 0usize;
    let mut han = 0usize;
    let mut arabic = 0usize;
    let mut greek = 0usize;
    let mut viet = 0usize;

    for ch in sample.chars() {
        let code = ch as u32;
        if (0x3040..=0x30FF).contains(&code) {
            kana += 1;
        } else if (0xAC00..=0xD7AF).contains(&code) {
            hangul += 1;
        } else if (0x4E00..=0x9FFF).contains(&code) {
            han += 1;
        } else if (0x0600..=0x06FF).contains(&code) {
            arabic += 1;
        } else if (0x0370..=0x03FF).contains(&code) {
            greek += 1;
        } else if matches!(
            ch.to_lowercase().next().unwrap_or(ch),
            'ă' | 'â'
                | 'đ'
                | 'ê'
                | 'ô'
                | 'ơ'
                | 'ư'
                | 'ạ'
                | 'ả'
                | 'ấ'
                | 'ầ'
                | 'ẩ'
                | 'ẫ'
                | 'ậ'
                | 'ắ'
                | 'ằ'
                | 'ẳ'
                | 'ẵ'
                | 'ặ'
                | 'ẹ'
                | 'ẻ'
                | 'ẽ'
                | 'ế'
                | 'ề'
                | 'ể'
                | 'ễ'
                | 'ệ'
                | 'ỉ'
                | 'ị'
                | 'ọ'
                | 'ỏ'
                | 'ố'
                | 'ồ'
                | 'ổ'
                | 'ỗ'
                | 'ộ'
                | 'ớ'
                | 'ờ'
                | 'ở'
                | 'ỡ'
                | 'ợ'
                | 'ụ'
                | 'ủ'
                | 'ứ'
                | 'ừ'
                | 'ử'
                | 'ữ'
                | 'ự'
                | 'ỳ'
                | 'ỵ'
                | 'ỷ'
                | 'ỹ'
        ) {
            viet += 1;
        }
    }

    if kana * 20 > total {
        return Some("ja");
    }
    if hangul * 5 > total {
        return Some("ko");
    }
    if han * 5 > total {
        return Some("zh");
    }
    if arabic * 5 > total {
        return Some("ar");
    }
    if greek * 5 > total {
        return Some("el");
    }
    if viet * 100 > total * 3 {
        return Some("vi");
    }

    let words: Vec<String> = sample
        .split(|c: char| !c.is_alphabetic() && c != '\'')
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();

    let mut best: Option<&'static str> = None;
    let mut best_hits = 0usize;
    for &(lang, common) in COMMON_WORDS {
        let hits = words
            .iter()
            .filter(|w| common.contains(&w.as_str()))
            .count();
        if hits > best_hits {
            best_hits = hits;
            best = Some(lang);
        }
    }
    best
}

/// Bounded sentence-level translation cache so finalized sentences are translated at most once.
#[derive(Clone, Debug, Default)]
pub struct TranslationCache {
    entries: BTreeMap<(String, String, String), String>,
    max_entries: usize,
}

impl TranslationCache {
    /// Creates a cache bounded at `max_entries`.
    #[must_use]
    pub const fn with_capacity(max_entries: usize) -> Self {
        Self {
            entries: BTreeMap::new(),
            max_entries,
        }
    }

    /// Looks up a previously translated sentence for `(source_lang, target_lang, text)`.
    #[must_use]
    pub fn get(&self, from: &str, to: &str, text: &str) -> Option<&str> {
        self.entries
            .get(&(from.to_owned(), to.to_owned(), text.to_owned()))
            .map(String::as_str)
    }

    /// Stores a translated sentence, evicting the oldest lexicographic entry when full.
    pub fn insert(&mut self, from: &str, to: &str, text: &str, translated: String) {
        let cap = if self.max_entries == 0 {
            256
        } else {
            self.max_entries
        };
        if self.entries.len() >= cap {
            self.entries.pop_first();
        }
        self.entries.insert(
            (from.to_owned(), to.to_owned(), text.to_owned()),
            translated,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{TimedWord, TranscriptSegment, guess_language, split_sentences};

    #[test]
    fn guesses_major_broadcast_languages() {
        assert_eq!(guess_language("今天晚上九点有欧冠直播。"), Some("zh"));
        assert_eq!(guess_language("今夜のニュースをお伝えします。"), Some("ja"));
        assert_eq!(guess_language("오늘 저녁 뉴스를 전해드립니다."), Some("ko"));
        assert_eq!(
            guess_language("The quick report is that you can watch this live in HD."),
            Some("en")
        );
        assert_eq!(
            guess_language("Le match est en direct et vous pouvez le regarder."),
            Some("fr")
        );
    }

    #[test]
    fn splits_words_into_sentences_with_cjk_spacing() {
        let en = TranscriptSegment {
            start: 0.0,
            end: 3.0,
            text: String::new(),
            words: vec![
                TimedWord {
                    text: "Hello".into(),
                    start: 0.0,
                    end: 0.5,
                },
                TimedWord {
                    text: "world.".into(),
                    start: 0.5,
                    end: 1.0,
                },
                TimedWord {
                    text: "Live".into(),
                    start: 1.2,
                    end: 1.8,
                },
                TimedWord {
                    text: "now!".into(),
                    start: 1.8,
                    end: 2.2,
                },
            ],
        };
        let out = split_sentences(&[en]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].text, "Hello world.");
        assert_eq!(out[1].text, "Live now!");

        let zh = TranscriptSegment {
            start: 0.0,
            end: 2.0,
            text: String::new(),
            words: vec![
                TimedWord {
                    text: "欢迎".into(),
                    start: 0.0,
                    end: 0.4,
                },
                TimedWord {
                    text: "收看。".into(),
                    start: 0.4,
                    end: 0.9,
                },
                TimedWord {
                    text: "闪电台".into(),
                    start: 1.0,
                    end: 1.6,
                },
            ],
        };
        let zh_out = split_sentences(&[zh]);
        assert_eq!(zh_out.len(), 2);
        assert_eq!(zh_out[0].text, "欢迎收看。");
        assert_eq!(zh_out[1].text, "闪电台");
    }
}
