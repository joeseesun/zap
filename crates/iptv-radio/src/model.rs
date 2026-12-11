// [INPUT]: depends on `serde` for serializable station, mood, and filter models.
// [OUTPUT]: exports `RadioMood`, `RadioStation`, `DirectoryFilter`, `HistoryEntry`, `BrowseGroup`, `BROWSE_GROUPS`, `LANGUAGES`, `REGIONS`, and Chinese label helpers.
// [POS]: core domain model of `iptv-radio`, mirroring `qiaomu-radio/plugin-src/{types,catalog}.ts`.
// [PROTOCOL]: Update this header on change, then check GEMINI.md

use serde::{Deserialize, Serialize};

/// The seven Qiaomu Radio scene/mood channels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RadioMood {
    /// Personalized mix ranked by local [`crate::TasteProfile`].
    #[default]
    Recommend,
    /// Ambient, chillout, and instrumental background music.
    Focus,
    /// Soul, lounge, and easy listening.
    Unwind,
    /// Jazz and smooth jazz.
    Jazz,
    /// Classical and orchestral music.
    Classical,
    /// Rock, dance, and electronic music.
    Energy,
    /// World, folk, and international music.
    World,
}

impl RadioMood {
    /// All seven moods in display order.
    pub const ALL: [Self; 7] = [
        Self::Recommend,
        Self::Focus,
        Self::Unwind,
        Self::Jazz,
        Self::Classical,
        Self::Energy,
        Self::World,
    ];

    /// Stable API slug matching `qiaomu-radio`.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Recommend => "recommend",
            Self::Focus => "focus",
            Self::Unwind => "unwind",
            Self::Jazz => "jazz",
            Self::Classical => "classical",
            Self::Energy => "energy",
            Self::World => "world",
        }
    }

    /// English display label.
    #[must_use]
    pub const fn label_en(self) -> &'static str {
        match self {
            Self::Recommend => "For You",
            Self::Focus => "Focus",
            Self::Unwind => "Unwind",
            Self::Jazz => "Jazz",
            Self::Classical => "Classical",
            Self::Energy => "Energy",
            Self::World => "World",
        }
    }

    /// Simplified Chinese display label.
    #[must_use]
    pub const fn label_zh(self) -> &'static str {
        match self {
            Self::Recommend => "为你推荐",
            Self::Focus => "专注",
            Self::Unwind => "松弛",
            Self::Jazz => "爵士",
            Self::Classical => "古典",
            Self::Energy => "能量",
            Self::World => "世界音乐",
        }
    }

    /// Effective directory mood used when querying remote APIs (`Recommend` queries `Focus` as base).
    #[must_use]
    pub const fn effective_query_mood(self) -> Self {
        match self {
            Self::Recommend => Self::Focus,
            other => other,
        }
    }

    /// Radio Browser tags associated with this mood.
    #[must_use]
    pub const fn tags(self) -> &'static [&'static str] {
        match self {
            Self::Recommend | Self::Focus => &["ambient", "chillout", "instrumental"],
            Self::Unwind => &["soul", "lounge", "easy listening"],
            Self::Jazz => &["jazz"],
            Self::Classical => &["classical"],
            Self::Energy => &["rock", "dance", "electronic"],
            Self::World => &["world", "folk", "international"],
        }
    }
}

/// A live internet radio station.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RadioStation {
    /// Stable station identifier (Radio Browser UUID or curated `cn-`/`global-` ID).
    pub id: String,
    /// Human-readable station name.
    pub name: String,
    /// Direct HTTPS stream URL (MP3, AAC, OGG, FLAC, or HLS).
    pub stream_url: String,
    /// Optional broadcaster homepage.
    #[serde(default)]
    pub homepage: String,
    /// Optional station logo URL.
    #[serde(default)]
    pub favicon: String,
    /// Genre / mood tags (at most 10).
    #[serde(default)]
    pub tags: Vec<String>,
    /// Display country name.
    #[serde(default)]
    pub country: String,
    /// Uppercase ISO-3166-1 alpha-2 country code.
    #[serde(default)]
    pub country_code: String,
    /// Broadcast language name.
    #[serde(default)]
    pub language: String,
    /// Stream codec label (e.g. `MP3`, `AAC`, `HLS`).
    #[serde(default)]
    pub codec: String,
    /// Nominal stream bitrate in kbps (`0` when unknown/adaptive).
    #[serde(default)]
    pub bitrate: u32,
    /// Directory vote count.
    #[serde(default)]
    pub votes: u64,
    /// Directory click count.
    #[serde(default)]
    pub click_count: u64,
    /// Provenance tag (e.g. `radio-browser`, `china-curated`, `global-curated`).
    #[serde(default)]
    pub source: String,
}

/// Listening history entry stored in [`crate::TasteProfile`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    /// Station that was played.
    pub station: RadioStation,
    /// Unix timestamp in seconds when playback started.
    pub listened_at_unix: i64,
}

/// Optional Radio Browser directory filter.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectoryFilter {
    /// Exact tag filter (e.g. `jazz`, `classical`, `news`).
    pub tag: Option<String>,
    /// ISO-3166-1 alpha-2 country code filter (e.g. `CN`, `US`, `JP`).
    pub country: Option<String>,
    /// Exact language filter (e.g. `chinese`, `english`, `japanese`).
    pub language: Option<String>,
}

impl DirectoryFilter {
    /// Returns `true` when any explicit tag, country, or language filter is active.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.tag.as_deref().is_some_and(|s| !s.is_empty())
            || self.country.as_deref().is_some_and(|s| !s.is_empty())
            || self.language.as_deref().is_some_and(|s| !s.is_empty())
    }
}

/// A curated genre category shown in the browse drawer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BrowseGroup {
    /// Simplified Chinese group label.
    pub label_zh: &'static str,
    /// English group label.
    pub label_en: &'static str,
    /// `(tag_slug, zh_label, en_label)` entries.
    pub items: &'static [(&'static str, &'static str, &'static str)],
}

/// Browse categories matching `qiaomu-radio`.
pub const BROWSE_GROUPS: &[BrowseGroup] = &[
    BrowseGroup {
        label_zh: "音乐",
        label_en: "Music",
        items: &[
            ("jazz", "爵士", "Jazz"),
            ("classical", "古典", "Classical"),
            ("electronic", "电子", "Electronic"),
            ("rock", "摇滚", "Rock"),
            ("pop", "流行", "Pop"),
            ("folk", "民谣", "Folk"),
            ("world", "世界音乐", "World"),
        ],
    },
    BrowseGroup {
        label_zh: "内容",
        label_en: "Spoken",
        items: &[
            ("news", "新闻", "News"),
            ("talk", "谈话", "Talk"),
            ("sports", "体育", "Sports"),
            ("culture", "文化", "Culture"),
        ],
    },
    BrowseGroup {
        label_zh: "声音",
        label_en: "Soundscapes",
        items: &[
            ("nature", "自然声音", "Nature"),
            ("ambient", "环境氛围", "Ambient"),
            ("meditation", "冥想", "Meditation"),
        ],
    },
];

/// Supported language filter presets `(slug, zh_label, en_label)`.
pub const LANGUAGES: &[(&str, &str, &str)] = &[
    ("", "全部语言", "All languages"),
    ("chinese", "中文", "Chinese"),
    ("english", "英语", "English"),
    ("japanese", "日语", "Japanese"),
    ("french", "法语", "French"),
    ("german", "德语", "German"),
    ("spanish", "西班牙语", "Spanish"),
];

/// Supported region filter presets `(iso2, zh_label, en_label)`.
pub const REGIONS: &[(&str, &str, &str)] = &[
    ("", "全部地区", "All regions"),
    ("CN", "中国", "China"),
    ("US", "美国", "United States"),
    ("GB", "英国", "United Kingdom"),
    ("JP", "日本", "Japan"),
    ("CA", "加拿大", "Canada"),
    ("DE", "德国", "Germany"),
    ("FR", "法国", "France"),
    ("AU", "澳大利亚", "Australia"),
];

/// Translates a Radio Browser / IPTV genre tag to Simplified Chinese when known.
#[must_use]
pub fn genre_label_zh(tag: &str) -> &str {
    match tag.trim().to_ascii_lowercase().as_str() {
        "jazz" | "smooth jazz" => "爵士",
        "classical" | "classical music" => "古典",
        "electronic" | "electro" | "edm" => "电子",
        "rock" => "摇滚",
        "classic rock" => "经典摇滚",
        "soft rock" => "轻摇滚",
        "pop" | "top 40" => "流行",
        "hits" | "classic hits" => "热歌",
        "oldies" | "retro" => "怀旧",
        "country" | "new country" => "乡村",
        "indie" | "alternative" => "独立音乐",
        "blues" => "蓝调",
        "hip hop" | "hip-hop" | "rap" => "说唱",
        "rnb" | "r&b" => "节奏布鲁斯",
        "metal" => "金属",
        "folk" => "民谣",
        "world" | "world music" => "世界音乐",
        "news" | "information" => "新闻",
        "talk" | "public radio" | "public" => "谈话",
        "sports" | "sport" => "体育",
        "culture" | "arts" => "文化",
        "movies" | "cinema" | "film" => "电影",
        "documentary" => "纪录片",
        "entertainment" => "娱乐",
        "music" => "音乐",
        "kids" | "children" => "少儿",
        "animation" | "anime" => "动漫",
        "education" | "science" => "科教",
        "business" | "finance" => "财经",
        "lifestyle" | "travel" | "cooking" => "生活",
        "comedy" => "喜剧",
        "general" | "classic" => "综合",
        "weather" => "气象",
        "nature" => "自然声音",
        "ambient" => "环境氛围",
        "meditation" => "冥想",
        "chillout" | "chill" => "驰放",
        "lounge" => "休闲音乐",
        "instrumental" => "器乐",
        "easy listening" => "轻音乐",
        "soul" => "灵魂乐",
        "dance" => "舞曲",
        "ambient and relaxation music" => "放松音乐",
        "relax" => "放松",
        "international" => "国际",
        _ => tag.trim(),
    }
}

/// Translates a common ISO-3166-1 alpha-2 code to Simplified Chinese.
#[must_use]
pub fn country_label_zh<'a>(code: &str, fallback: &'a str) -> &'a str {
    match code.to_ascii_uppercase().as_str() {
        "US" => "美国",
        "GB" => "英国",
        "CN" => "中国",
        "CA" => "加拿大",
        "DE" => "德国",
        "JP" => "日本",
        "FR" => "法国",
        "AU" => "澳大利亚",
        "CH" => "瑞士",
        "TW" => "中国台湾",
        "HK" => "中国香港",
        _ if !fallback.is_empty() => fallback,
        _ => "全球",
    }
}
