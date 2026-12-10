//! Guide labels and channel language classification at the app's current language.

use iptv_core::guide::{GroupName, Listing, Schedule};
use iptv_presentation::lists::Entry;

/// Infers the primary broadcast ISO-639-1 language code (`"zh"`, `"en"`, `"ja"`, `"ko"`,
/// `"fr"`, `"es"`, `"de"`, `"it"`) from a channel's group label and display name.
/// Foreign broadcasters are matched before CJK fallback so channels with Chinese glosses
/// (e.g. `"CNA 新加坡亚洲新闻台 HD"`, `"QVC Japan 日本直播 1080p"`) stay accurately tagged.
pub(crate) fn detect_channel_language(group: &str, name: &str) -> &'static str {
    let low = name.to_ascii_lowercase();
    let grp_low = group.to_ascii_lowercase();

    // Japanese
    if low.contains("japan")
        || low.contains("nhk")
        || low.contains("tokyo")
        || low.contains("j-wave")
        || low.contains("gaki no tsukai")
        || name.contains("日本")
        || name.contains("日语")
        || name.contains("東京")
        || name.contains("朝日")
    {
        return "ja";
    }
    // French (check CGTN Français / France 24 Français before generic CGTN/English)
    if name.contains("Français")
        || low.contains("francais")
        || low.contains("france musique")
        || low.contains("france inter")
        || low.contains("chine merveille")
        || low.contains("7 info")
        || low.contains("fip")
        || low.contains("tsf jazz")
        || low.contains("bfm")
        || low.contains("tv5")
        || name.contains("法国")
        || name.contains("法语")
    {
        return "fr";
    }
    // Spanish (check CGTN Español / France 24 Español before generic CGTN/English)
    if name.contains("Español")
        || low.contains("espanol")
        || name.contains("Televisión")
        || low.contains("canaria")
        || low.contains("ahora tv")
        || low.contains("a nove")
        || low.contains("rtve")
        || low.contains("telemundo")
        || name.contains("西语")
        || name.contains("西班牙")
    {
        return "es";
    }
    // English broadcasters that carry Asian/European region glosses
    if low.contains("bbc")
        || low.contains("cna")
        || low.contains("cgtn")
        || low.contains("france 24 english")
        || low.contains("trt world")
        || low.contains("wion")
        || low.contains("arirang")
        || low.starts_with("rt ")
        || low.contains("brit asia")
        || low.contains("6 wise")
        || low.contains("abhp")
        || low.contains("discovering china")
        || low.contains("china travel")
        || low.contains("close-up china")
        || low.contains("cnn")
        || low.contains("bloomberg")
        || low.contains("sky news")
        || low.contains("al jazeera")
        || low.contains("english")
        || name.contains("英语")
        || name.contains("英文")
        || name.contains("英国")
        || name.contains("美国")
    {
        return "en";
    }
    // Korean
    if low.contains("korea")
        || low.contains("mbc")
        || low.contains("kbs")
        || low.contains("sbs")
        || low.contains("lotte")
        || name.contains("韩国")
        || name.contains("韩语")
    {
        return "ko";
    }
    // German
    if low.contains("3sat")
        || low.contains("swiss")
        || low.contains("deutsch")
        || low.contains("bayern")
        || name.contains("德语")
        || name.contains("德国")
    {
        return "de";
    }
    // Italian
    if low.starts_with("rai ")
        || low.contains("venice")
        || low.contains("italia")
        || name.contains("意语")
        || name.contains("意大利")
    {
        return "it";
    }
    // Chinese
    if group.contains("中文")
        || group.contains("华语")
        || group.contains("央视")
        || group.contains("卫视")
        || group.contains("港澳")
        || group.contains("台湾")
        || grp_low.contains("chinese")
        || name.contains("卫视")
        || name.contains("CCTV")
        || name.contains("央广")
        || name.contains("之声")
        || name.contains("广播")
        || name.contains("浙江")
        || name.contains("河北")
        || name.contains("广东")
        || name.contains("客家")
        || name.contains("东莞")
        || name.contains("哈尔滨")
        || name.contains("之江")
        || name.contains("中文")
        || name.contains("华语")
        || name.chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c))
    {
        return "zh";
    }
    "en"
}

/// Compact pill text displayed on channel cards to identify the broadcast language.
pub(crate) fn language_badge(code: &str) -> &'static str {
    match code {
        "zh" => "中文",
        "ja" => "JA",
        "ko" => "KO",
        "fr" => "FR",
        "es" => "ES",
        "de" => "DE",
        "it" => "IT",
        _ => "EN",
    }
}

pub fn listing(listing: Option<Listing>) -> String {
    iptv_presentation::listings::listing_text(listing, crate::kit::i18n::language())
}

pub fn group(name: GroupName) -> String {
    crate::kit::i18n::group_label(name)
}

/// Localize built-in lists by identity; provider group names are opaque.
pub fn entry_name(entry: usize, catalog: &dyn Schedule) -> String {
    group(iptv_presentation::lists::entry_name(entry, catalog))
}

/// Expansion state of a playlist heading in a combined guide.
pub(crate) fn playlist_expanded(entry: usize, schedule: &dyn Schedule) -> Option<bool> {
    match Entry::at(entry) {
        Entry::Group(group) if schedule.group_is_playlist(group) => {
            Some(!schedule.group_is_collapsed(group))
        }
        _ => None,
    }
}

/// The disclosure triangle of a playlist heading: ▶ folded, ▼ open.
pub(crate) fn playlist_arrow(expanded: Option<bool>) -> &'static str {
    match expanded {
        Some(false) => "▶",
        Some(true) => "▼",
        None => "",
    }
}

pub(crate) fn browser_entry_name(entry: usize, schedule: &dyn Schedule) -> String {
    let name = entry_name(entry, schedule);
    if let Entry::Group(group) = Entry::at(entry)
        && schedule.group_depth(group) > 0
    {
        return format!("    {name}");
    }
    name
}

#[cfg(test)]
mod tests {
    use super::{detect_channel_language, language_badge};

    #[test]
    fn detects_channel_languages_accurately() {
        assert_eq!(detect_channel_language("电视 · 中文高清", "河北卫视 4K"), "zh");
        assert_eq!(detect_channel_language("电视 · 中文高清", "浙江卫视 1080p"), "zh");
        assert_eq!(detect_channel_language("电台 · 中文精选", "央广中国之声"), "zh");
        assert_eq!(detect_channel_language("电视 · 国际新闻", "BBC News Live HD"), "en");
        assert_eq!(detect_channel_language("电视 · 国际新闻", "CNA 新加坡亚洲新闻台 HD"), "en");
        assert_eq!(detect_channel_language("电视 · 国际新闻", "CGTN 国际新闻 HD"), "en");
        assert_eq!(detect_channel_language("电视 · 国际新闻", "Arirang TV 韩国阿里郎 HD"), "en");
        assert_eq!(detect_channel_language("电视 · 国际新闻", "QVC Japan 日本直播 1080p"), "ja");
        assert_eq!(detect_channel_language("电视 · 国际新闻", "MBC America 韩国频道 HD"), "ko");
        assert_eq!(detect_channel_language("电视 · 国际新闻", "France 24 Français 1080p"), "fr");
        assert_eq!(detect_channel_language("电视 · 国际新闻", "7 Info 法国新闻 HD"), "fr");
        assert_eq!(detect_channel_language("电视 · 纪录片与旅行", "Chine Merveille 魅力中国 1080p"), "fr");
        assert_eq!(detect_channel_language("电视 · 国际新闻", "France 24 Español 1080p"), "es");
        assert_eq!(detect_channel_language("电视 · 国际新闻", "Televisión Canaria 西语 1080p"), "es");
        assert_eq!(detect_channel_language("电视 · 欧洲频道", "CGTN Français 法语 1080p"), "fr");
        assert_eq!(detect_channel_language("电视 · 欧洲频道", "CGTN Español 西语 1080p"), "es");
        assert_eq!(detect_channel_language("电视 · 欧洲频道", "3sat (德国) HD"), "de");
        assert_eq!(detect_channel_language("电视 · 欧洲频道", "Rai 1 (意大利) HD"), "it");
        assert_eq!(detect_channel_language("电视 · 日韩频道", "Gaki no Tsukai 日本 HD"), "ja");
        assert_eq!(detect_channel_language("电视 · 日韩频道", "Lotte OneTV 韩国 HD"), "ko");
        assert_eq!(detect_channel_language("电视 · 欧美英语", "Brit Asia TV (英国) 1080p"), "en");
        assert_eq!(detect_channel_language("电台 · 爵士 (Jazz)", "Radio Swiss Jazz"), "de");
        assert_eq!(detect_channel_language("电台 · 古典 (Classical)", "Venice Classic Radio"), "it");

        assert_eq!(language_badge("zh"), "中文");
        assert_eq!(language_badge("en"), "EN");
        assert_eq!(language_badge("ja"), "JA");
        assert_eq!(language_badge("ko"), "KO");
        assert_eq!(language_badge("fr"), "FR");
        assert_eq!(language_badge("es"), "ES");
        assert_eq!(language_badge("de"), "DE");
        assert_eq!(language_badge("it"), "IT");
    }
}
