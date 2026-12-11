// [INPUT]: depends on `crate::curated` and `crate::model::{RadioMood, RadioStation}`.
// [OUTPUT]: exports `render_m3u` and `render_curated_pack_m3u` emitting language-tagged `#EXTM3U` playlists (109 verified 4K/1080p/720p live TV channels + 68 live radio stations) compatible with `iptv-providers`.
// [POS]: bridge between `iptv-radio` and Zap's universal M3U/Live TV playlist pipeline.
// [PROTOCOL]: Update this header on change, then check GEMINI.md

use std::fmt::Write as _;

use crate::curated::{china_curated_stations, curated_for_mood};
use crate::model::{RadioMood, RadioStation};

fn escape_attr(value: &str) -> String {
    value.replace(['"', '\r', '\n'], " ").trim().to_owned()
}

fn clean_display(value: &str) -> String {
    value.replace(['\r', '\n'], " ").trim().to_owned()
}

fn station_lang_code(station: &RadioStation) -> &'static str {
    let l = station.language.to_ascii_lowercase();
    if l.contains("中文") || l.contains("普通话") || l.contains("chinese") || station.country_code == "CN" {
        "zh"
    } else if l.contains("french") || l.contains("法") || station.country_code == "FR" {
        "fr"
    } else if l.contains("german") || l.contains("德") || station.country_code == "DE" || station.country_code == "CH" {
        "de"
    } else if l.contains("japanese") || l.contains("日") || station.country_code == "JP" {
        "ja"
    } else if l.contains("korean") || l.contains("韩") || station.country_code == "KR" {
        "ko"
    } else if l.contains("spanish") || l.contains("西") || station.country_code == "ES" {
        "es"
    } else if l.contains("italian") || l.contains("意") || station.country_code == "IT" {
        "it"
    } else {
        "en"
    }
}

fn push_station(out: &mut String, station: &RadioStation, group_title: &str) {
    let id = escape_attr(&station.id);
    let name = escape_attr(&station.name);
    let logo = escape_attr(&station.favicon);
    let group = escape_attr(group_title);
    let lang = station_lang_code(station);
    let display = clean_display(&station.name);
    let _ = writeln!(
        out,
        "#EXTINF:-1 tvg-id=\"{id}\" tvg-name=\"{name}\" tvg-logo=\"{logo}\" tvg-language=\"{lang}\" group-title=\"{group}\" radio=\"true\",{display}"
    );
    let _ = writeln!(out, "{}", station.stream_url.trim());
}

/// Renders a list of radio stations as an `#EXTM3U` playlist under `group_title`.
#[must_use]
pub fn render_m3u(stations: &[RadioStation], group_title: &str) -> String {
    let mut out = String::from("#EXTM3U\n");
    for station in stations {
        if station.stream_url.starts_with("https://") {
            push_station(&mut out, station, group_title);
        }
    }
    out
}

/// Default public XMLTV EPG feed bundled into Zap's curated pack header so multi-day
/// schedules populate automatically without manual EPG setup.
pub const DEFAULT_PUBLIC_EPG_URL: &str = "https://epg.pw/xmltv/epg_CN.xml.gz";

fn epg_tvg_name(display_name: &str) -> String {
    let mut s = clean_display(display_name);
    for suffix in [
        " 4K",
        " 超高清",
        " 1080p",
        " 720p",
        " HD",
        " Live",
        " 中文国际",
        " 新闻",
        " (英国)",
        " (美国)",
        " (意大利)",
        " (德国)",
        " (西班牙)",
    ] {
        if let Some(stripped) = s.strip_suffix(suffix) {
            s = stripped.trim().to_owned();
        }
    }
    if let Some(rest) = s.strip_prefix("CCTV-") {
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() {
            return format!("CCTV{digits}");
        }
    }
    escape_attr(&s)
}

fn push_video_channel(
    out: &mut String,
    id: &str,
    name: &str,
    lang: &str,
    group_title: &str,
    url: &str,
    logo: &str,
) {
    let id = escape_attr(id);
    let tvg_name = epg_tvg_name(name);
    let group = escape_attr(group_title);
    let logo = escape_attr(logo);
    let display = clean_display(name);
    let _ = writeln!(
        out,
        "#EXTINF:-1 tvg-id=\"{id}\" tvg-name=\"{tvg_name}\" tvg-logo=\"{logo}\" tvg-language=\"{lang}\" group-title=\"{group}\",{display}"
    );
    let _ = writeln!(out, "{}", url.trim());
}

fn push_raw_radio(out: &mut String, id: &str, name: &str, group_title: &str, url: &str, logo: &str) {
    let id = escape_attr(id);
    let escaped_name = escape_attr(name);
    let group = escape_attr(group_title);
    let logo = escape_attr(logo);
    let display = clean_display(name);
    let _ = writeln!(
        out,
        "#EXTINF:-1 tvg-id=\"{id}\" tvg-name=\"{escaped_name}\" tvg-logo=\"{logo}\" tvg-language=\"zh\" group-title=\"{group}\" radio=\"true\",{display}"
    );
    let _ = writeln!(out, "{}", url.trim());
}

/// Verified live TV channels merged from `vbskycn/iptv`, `Free-TV/IPTV`, `fanmingming/live`,
/// `iptv-org`, and `qiaomu-iptv`, organized by category and country/language.
const CURATED_HD_TV: [(&str, &str, &str, &str, &str, &str); 109] = [
    ("tv-cctv13", "CCTV-13 新闻 1080p", "zh", "电视 · 央视与卫视", "http://ali-m-l.cztv.com/channels/lantian/channel21/1080p.m3u8", "https://tb.zbds.top/logo/CCTV13.png"),
    ("tv-cctv4-eu", "CCTV-4 中文国际 HD", "zh", "电视 · 央视与卫视", "https://dash2.antik.sk/live/test_cctv_tizen/playlist.m3u8", "https://i.imgur.com/kx8metk.png"),
    ("tv-cctv-plus", "CCTV+ 国际新闻", "zh", "电视 · 央视与卫视", "https://cd-live-stream.news.cctvplus.com/live/smil:CHANNEL2.smil/playlist.m3u8", "https://i.imgur.com/qSg862A.png"),
    ("tv-hunan-4k", "湖南卫视 4K", "zh", "电视 · 央视与卫视", "http://hlsal-ldvt.qing.mgtv.com/nn_live/nn_x64/Y2RuZXhfaWQ9YWxfaGxzX2xkdnQmZT02OTE0NjA0JnY9MSZpZD1ITldTWkdTVCZzPTcwN2RiYTc2YzJjNmJmMTQ4MmUyZGYzOWU2NWM3YWFi/HNWSZGST.m3u8", "https://tb.zbds.top/logo/湖南卫视.png"),
    ("tv-dragon-4k", "东方卫视 4K", "zh", "电视 · 央视与卫视", "https://bp-resource-dfl.bestv.cn/148/3/video.m3u8", "https://tb.zbds.top/logo/东方卫视4K.png"),
    ("tv-hebei-4k", "河北卫视 4K", "zh", "电视 · 央视与卫视", "https://event.pull.hebtv.com/live/live101.m3u8", "https://i.imgur.com/Z5Ppzbi.png"),
    ("tv-suzhou-4k", "苏州 4K 超高清", "zh", "电视 · 央视与卫视", "https://tylive.kan0512.com/norecord/csztv4k_4k.m3u8", "https://gitee.com/suxuang/logo/raw/master/mylogo/苏州4K.png"),
    ("tv-zhejiang-hd", "浙江卫视 1080p", "zh", "电视 · 央视与卫视", "https://ali-m-l.cztv.com/channels/lantian/channel001/1080p.m3u8", "https://live.fanmingming.cn/tv/浙江卫视.png"),
    ("tv-guangdong-hd", "广东卫视 HD", "zh", "电视 · 央视与卫视", "https://h5cul1yar48um3t.wcetv.com/hls/gdsatellite.m3u8", "https://parco-zh.github.io/demo/guangdong.jpg"),
    ("tv-dongnan-hd", "东南卫视 1080p", "zh", "电视 · 央视与卫视", "http://live.zohi.tv/video/s10001-fztv-3/index.m3u8", "https://tb.zbds.top/logo/东南卫视.png"),
    ("tv-jilin-hd", "吉林卫视 1080p", "zh", "电视 · 央视与卫视", "http://221.7.175.154:8445/tsfile/live/1014_1.m3u8?key=txiptv&playlive=1&authid=0", "https://www.xn--rgv465a.top/tvlogo/吉林卫视.png"),
    ("tv-shanxi-hd", "山西卫视 1080p", "zh", "电视 · 央视与卫视", "http://m3u8.channel.wsrtv.com.cn/cms/videos/nmip-media/channellive/channel7/playlist.m3u8", "https://tb.zbds.top/logo/山西卫视.png"),
    ("tv-neimeng-hd", "内蒙古卫视 1080p", "zh", "电视 · 央视与卫视", "http://play1-qk.nmtv.cn/live/1769652018126032.m3u8", "https://i.imgur.com/WeugJBE.png"),
    ("tv-xinjiang-hd", "新疆卫视 1080p", "zh", "电视 · 央视与卫视", "http://218.84.12.186:8001/hls/main/playlist.m3u8?zxinjd", "https://tb.zbds.top/logo/新疆卫视.png"),
    ("tv-sichuan-edu", "四川科教 1080p", "zh", "电视 · 央视与卫视", "http://182.150.115.21:8030/pcgacg/pcgacg_0.m3u8", "https://gitee.com/suxuang/epglogo/raw/master/sichuan/Sichuan7.png"),
    ("tv-nanguo-hd", "南国都市 1080p", "zh", "电视 · 央视与卫视", "https://tencentplay.gztv.com/live/nanguodushi.m3u8?txSecret=550af55c0ea34ce492748481415b6dfa&txTime=1903e7b17de", "https://gh.tryxd.cn/raw.githubusercontent.com/suxuang/myIPTV/main/tvlog/南国都市.png"),
    ("tv-zj-blue-news", "中国蓝新闻 1080p", "zh", "电视 · 央视与卫视", "http://ali-m-l.cztv.com/channels/lantian/channel009/1080p.m3u8", "https://www.xn--rgv465a.top/tvlogo/中国蓝新闻.png"),
    ("tv-gz-comp", "广州综合 HD", "zh", "电视 · 央视与卫视", "http://tencentplay.gztv.com/live/zonghes.m3u8?txSecret=c8dbe86d6f86eb1a21999ab479fd5667&txTime=18d3c4690e8", "https://tb.zbds.top/logo/广州综合.png"),
    ("tv-gz-news", "广州新闻 HD", "zh", "电视 · 央视与卫视", "http://tencentplay.gztv.com/live/xinwen.m3u8?txSecret=d2c2db0b598c02ec1b5623728434d367&txTime=18d57929bd3", "https://tb.zbds.top/logo/广州新闻.png"),
    ("tv-nj-news", "南京新闻综合 HD", "zh", "电视 · 央视与卫视", "http://nklive.nbs.cn/hls/d511bc9d-a694-4453-b3a2-4fc842cc97a1/index.m3u8", "https://www.xn--rgv465a.top/tvlogo/南京新闻综合.png"),
    ("tv-nj-edu", "南京教科 HD", "zh", "电视 · 央视与卫视", "http://nklive.nbs.cn/hls/75b3c462-b831-4de7-a34b-5d3221db2069/index.m3u8", "https://www.xn--rgv465a.top/tvlogo/南京教科.png"),
    ("tv-sz-news", "苏州新闻综合 1080p", "zh", "电视 · 央视与卫视", "https://live-auth.51kandianshi.com/szgd/csztv1.m3u8", "https://gitee.com/suxuang/epglogo/raw/master/jiangsu/Suzhou1.png"),
    ("tv-fz-life", "福州生活 1080p", "zh", "电视 · 央视与卫视", "http://live.zohi.tv:80/video/s10001-fztv-3/index.m3u8", "https://www.xn--rgv465a.top/tvlogo/福州生活.png"),
    ("tv-nn-life", "南宁都市生活 HD", "zh", "电视 · 央视与卫视", "http://615bbf179ba53515dccad7b1da5d1ad9.livehwc3.cn/hls.nntv.cn/nnlive/WLSH_24.m3u8?sub_m3u8=true&edge_slice=true&user_session_id=2598844eaee8a4265e706fc14b3fc11d", "https://www.xn--rgv465a.top/tvlogo/南宁都市生活.png"),
    ("tv-zj-movie", "浙江影视娱乐 1080p", "zh", "电视 · 央视与卫视", "https://ali-m-l.cztv.com/channels/lantian/channel005/1080p.m3u8", "https://live.fanmingming.cn/tv/浙江影视娱乐.png"),
    ("tv-zj-news", "浙江新闻 1080p", "zh", "电视 · 央视与卫视", "https://ali-m-l.cztv.com/channels/lantian/channel007/1080p.m3u8", "https://live.fanmingming.cn/tv/浙江新闻.png"),
    ("tv-zj-econ", "浙江经济生活 1080p", "zh", "电视 · 央视与卫视", "https://ali-m-l.cztv.com/channels/lantian/channel003/1080p.m3u8", "https://live.fanmingming.cn/tv/浙江经济生活.png"),
    ("tv-zj-qianjiang", "浙江钱江都市 1080p", "zh", "电视 · 央视与卫视", "https://ali-m-l.cztv.com/channels/lantian/channel002/1080p.m3u8", "https://live.fanmingming.cn/tv/钱江都市.png"),
    ("tv-zj-edu", "浙江教科影视 1080p", "zh", "电视 · 央视与卫视", "https://ali-m-l.cztv.com/channels/lantian/channel004/1080p.m3u8", "https://live.fanmingming.cn/tv/浙江教科影视.png"),
    ("tv-zj-life", "浙江民生休闲 1080p", "zh", "电视 · 央视与卫视", "https://ali-m-l.cztv.com/channels/lantian/channel006/1080p.m3u8", "https://live.fanmingming.cn/tv/浙江民生休闲.png"),
    ("tv-zj-intl", "浙江国际 1080p", "zh", "电视 · 央视与卫视", "https://ali-m-l.cztv.com/channels/lantian/channel010/1080p.m3u8", "https://live.fanmingming.cn/tv/浙江国际.png"),
    ("tv-hakka-hd", "客家卫视 HD", "zh", "电视 · 央视与卫视", "https://h5cul1yar48um3t.wcetv.com/hls/hakkatv.m3u8", "https://i.imgur.com/1CdGSbU.png"),
    ("tv-dongguan-hd", "东莞新闻综合 HD", "zh", "电视 · 央视与卫视", "https://stream.sun0769.com/dgrtv1/mp4tv1_800/index.m3u8", "https://www.tvchinese.net/uploads/tv/dgtv1.jpg"),
    ("tv-harbin-movie", "哈尔滨影视频道", "zh", "电视 · 央视与卫视", "https://stream.hrbtv.net/yspd/playlist.m3u8", "https://www.tvchinese.net/uploads/tv/haerbin.jpg"),
    ("tv-mv-zxc", "周星驰电影 1080p", "zh", "电视 · 电影与武侠", "https://live.metshop.top/huya/11342412", "https://gitee.com/suxuang/logo/raw/master/mylogo/虎牙直播.png"),
    ("tv-mv-lzy", "林正英电影 1080p", "zh", "电视 · 电影与武侠", "https://live.metshop.top/huya/11342421", "https://gitee.com/suxuang/logo/raw/master/mylogo/虎牙直播.png"),
    ("tv-mv-ldh", "刘德华电影 HD", "zh", "电视 · 电影与武侠", "https://live.metshop.top/huya/11342424", "https://gitee.com/suxuang/logo/raw/master/mylogo/虎牙直播.png"),
    ("tv-mv-gtl", "古天乐电影 HD", "zh", "电视 · 电影与武侠", "https://live.metshop.top/huya/29982675", "https://gitee.com/suxuang/logo/raw/master/mylogo/虎牙直播.png"),
    ("tv-mv-ljh", "梁家辉电影 1080p", "zh", "电视 · 电影与武侠", "http://live.metshop.top/huya/11342429?cdn=alicdn", "https://gcore.jsdelivr.net/gh/yuanzl77/TVlogo@master/png/电影_梁家辉.png"),
    ("tv-mv-zzd", "甄子丹电影 HD", "zh", "电视 · 电影与武侠", "https://live.metshop.top/huya/11352935", "https://gitee.com/suxuang/logo/raw/master/mylogo/虎牙直播.png"),
    ("tv-mv-st", "沈腾电影 HD", "zh", "电视 · 电影与武侠", "https://live.metshop.top/huya/11601968", "https://gitee.com/suxuang/logo/raw/master/mylogo/虎牙直播.png"),
    ("tv-mv-hb", "黄渤电影 HD", "zh", "电视 · 电影与武侠", "https://live.metshop.top/huya/11352876", "https://gitee.com/suxuang/logo/raw/master/mylogo/虎牙直播.png"),
    ("tv-mv-spidey", "蜘蛛侠电影 HD", "zh", "电视 · 电影与武侠", "http://live.metshop.top/huya/21059599?cdn=alicdn", "https://gcore.jsdelivr.net/gh/yuanzl77/TVlogo@master/png/电影_蜘蛛侠.png"),
    ("tv-mv-jywx", "金庸武侠 HD", "zh", "电视 · 电影与武侠", "https://live.metshop.top/huya/11342435", "https://gitee.com/suxuang/logo/raw/master/mylogo/虎牙直播.png"),
    ("tv-mv-sdyxz", "射雕英雄传 HD", "zh", "电视 · 电影与武侠", "https://live.metshop.top/huya/23824164", "https://gitee.com/suxuang/logo/raw/master/mylogo/埋堆堆.png"),
    ("tv-mv-dtslz", "大唐双龙传 1080p", "zh", "电视 · 电影与武侠", "https://live.metshop.top/huya/29465850", "https://gitee.com/suxuang/logo/raw/master/mylogo/埋堆堆.png"),
    ("tv-mv-xqj", "寻秦记 HD", "zh", "电视 · 电影与武侠", "https://live.metshop.top/huya/30080146", "https://gitee.com/suxuang/logo/raw/master/mylogo/埋堆堆.png"),
    ("tv-mv-csj", "创世纪 1080p", "zh", "电视 · 电影与武侠", "https://live.metshop.top/huya/29465852", "https://gitee.com/suxuang/logo/raw/master/mylogo/埋堆堆.png"),
    ("tv-mv-dsd", "大时代 HD", "zh", "电视 · 电影与武侠", "https://live.metshop.top/huya/23865161", "https://gitee.com/suxuang/logo/raw/master/mylogo/埋堆堆.png"),
    ("tv-mv-jzyn", "金枝欲孽 1080p", "zh", "电视 · 电影与武侠", "https://live.metshop.top/huya/29465847", "https://gitee.com/suxuang/logo/raw/master/mylogo/埋堆堆.png"),
    ("tv-mv-tqsj", "陀枪师姐 1080p", "zh", "电视 · 电影与武侠", "https://live.metshop.top/huya/29465857", "https://gitee.com/suxuang/logo/raw/master/mylogo/埋堆堆.png"),
    ("tv-mv-fsb", "封神榜 1080p", "zh", "电视 · 电影与武侠", "https://live.metshop.top/huya/29465849", "https://gitee.com/suxuang/logo/raw/master/mylogo/埋堆堆.png"),
    ("tv-mv-chjx", "楚汉骄雄 1080p", "zh", "电视 · 电影与武侠", "https://live.metshop.top/huya/29465854", "https://gitee.com/suxuang/logo/raw/master/mylogo/埋堆堆.png"),
    ("tv-mv-wx", "武侠电影 HD", "zh", "电视 · 电影与武侠", "https://live.metshop.top/huya/11342427", "https://gitee.com/suxuang/logo/raw/master/mylogo/虎牙直播.png"),
    ("tv-mv-action", "电影动作电影 HD", "zh", "电视 · 电影与武侠", "http://live.metshop.top/huya/11602077?cdn=alicdn", "https://gcore.jsdelivr.net/gh/yuanzl77/TVlogo@master/png/电影_动作电影.png"),
    ("tv-mv-crime", "电影犯罪片 1080p", "zh", "电视 · 电影与武侠", "http://live.metshop.top/huya/11352974?cdn=alicdn", "https://gcore.jsdelivr.net/gh/yuanzl77/TVlogo@master/png/电影_犯罪片.png"),
    ("tv-mv-comedy", "电影喜剧专场 HD", "zh", "电视 · 电影与武侠", "http://live.metshop.top/huya/11602044?cdn=alicdn", "https://gcore.jsdelivr.net/gh/yuanzl77/TVlogo@master/png/电影_喜剧专场.png"),
    ("tv-mv-war", "战争电影 HD", "zh", "电视 · 电影与武侠", "https://live.metshop.top/huya/21059574", "https://gitee.com/suxuang/logo/raw/master/mylogo/虎牙直播.png"),
    ("tv-mv-gun", "枪战电影 HD", "zh", "电视 · 电影与武侠", "https://live.metshop.top/huya/21059579", "https://gitee.com/suxuang/logo/raw/master/mylogo/虎牙直播.png"),
    ("tv-mv-monster", "怪兽电影 HD", "zh", "电视 · 电影与武侠", "https://live.metshop.top/huya/21059577", "https://gitee.com/suxuang/logo/raw/master/mylogo/虎牙直播.png"),
    ("tv-mv-doom", "末日电影合集 HD", "zh", "电视 · 电影与武侠", "https://live.metshop.top/yy/1354889019", "https://gitee.com/suxuang/logo/raw/master/mylogo/虎牙直播.png"),
    ("tv-mv-spy", "谍战电影 HD", "zh", "电视 · 电影与武侠", "https://live.metshop.top/huya/21059585", "https://gitee.com/suxuang/logo/raw/master/mylogo/虎牙直播.png"),
    ("tv-zj-kids", "浙江少儿 1080p", "zh", "电视 · 动漫与少儿", "https://ali-m-l.cztv.com/channels/lantian/channel008/1080p.m3u8", "https://live.fanmingming.cn/tv/浙江少儿.png"),
    ("tv-kd-slamdunk", "灌篮高手 HD", "zh", "电视 · 动漫与少儿", "https://live.metshop.top/yy/1382735626", "https://ghproxy.net/raw.githubusercontent.com/suxuang/myIPTV/main/img/灌篮高手.png"),
    ("tv-kd-doraemon", "哆啦A梦 HD", "zh", "电视 · 动漫与少儿", "https://live.metshop.top/huya/11601963", "https://ghproxy.net/raw.githubusercontent.com/suxuang/myIPTV/main/img/哆啦A梦.png"),
    ("tv-kd-tomjerry", "猫和老鼠 HD", "zh", "电视 · 动漫与少儿", "https://live.metshop.top/huya/11352879", "https://ghproxy.net/raw.githubusercontent.com/suxuang/myIPTV/main/img/猫和老鼠.png"),
    ("tv-kd-cook", "中华小当家 HD", "zh", "电视 · 动漫与少儿", "https://live.metshop.top/huya/11342413", "https://ghproxy.net/raw.githubusercontent.com/suxuang/myIPTV/main/img/中华小当家.png"),
    ("tv-kd-sheep", "喜羊羊与灰太狼 HD", "zh", "电视 · 动漫与少儿", "https://live.metshop.top/huya/23865080", "https://ghproxy.net/raw.githubusercontent.com/suxuang/myIPTV/main/img/喜羊羊灰太狼.png"),
    ("tv-kd-fuzhou", "福州少儿 1080p", "zh", "电视 · 动漫与少儿", "http://live.zohi.tv/video/s10001-fztv-4/index.m3u8", "https://www.xn--rgv465a.top/tvlogo/福州少儿.png"),
    ("tv-zhijiang-doc", "之江纪录 1080p", "zh", "电视 · 纪录片与旅行", "https://ali-m-l.cztv.com/channels/lantian/channel012/1080p.m3u8", "https://live.fanmingming.cn/tv/之江纪录.png"),
    ("tv-cgtn-doc", "CGTN Documentary 纪录片 1080p", "en", "电视 · 纪录片与旅行", "https://english-livebkali.cgtn.com/live/doccgtn.m3u8", "https://live.fanmingming.cn/tv/CGTN纪录.png"),
    ("tv-discovering-china", "Discovering China 发现中国 1080p", "en", "电视 · 纪录片与旅行", "https://fastlive.cctvplus.com/out/v1/8442c3bfd4c64a3984389328f6087879/index.m3u8", "https://i.imgur.com/wr2bLaA.png"),
    ("tv-china-travel", "China Travel 游历中国 1080p", "en", "电视 · 纪录片与旅行", "https://fastlive.cctvplus.com/out/v1/ca6f9297b7314a63959435028af287fc/index.m3u8", "https://i.imgur.com/vSgY3CD.png"),
    ("tv-closeup-china", "Close-Up China 聚焦中国 1080p", "en", "电视 · 纪录片与旅行", "https://fastlive.cctvplus.com/out/v1/8b4721e0e55f41c0b6dc1f62a79f4a2d/index.m3u8", "https://i.imgur.com/Erol9gj.png"),
    ("tv-chine-merveille", "Chine Merveille 魅力中国 1080p", "fr", "电视 · 纪录片与旅行", "https://fastlive.cctvplus.com/out/v1/a0730029752d4af7b1e5cc03d4e9c361/index.m3u8", "https://i.imgur.com/FlbLRC4.png"),
    ("tv-bbc-news", "BBC News Live HD", "en", "电视 · 欧美英语", "https://vs-hls-push-ww-live.akamaized.net/x=4/i=urn:bbc:pips:service:bbc_news_channel_hd/t=3840/v=pv14/b=5070016/main.m3u8", ""),
    ("tv-cna-sg", "CNA 新加坡亚洲新闻台 HD", "en", "电视 · 欧美英语", "https://d2e1asnsl7br7b.cloudfront.net/7782e205e72f43aeb4a48ec97f66ebbe/index_4.m3u8", ""),
    ("tv-cgtn-en", "CGTN 国际新闻 HD", "en", "电视 · 欧美英语", "https://english-livebkali.cgtn.com/live/encgtn.m3u8", "https://live.fanmingming.cn/tv/CGTN.png"),
    ("tv-cgtn-biz", "CGTN Global Biz 财经 1080p", "en", "电视 · 欧美英语", "https://fastlive.cctvplus.com/out/v1/2b3d8a0c805d437f9dc85b764c2ac599/index.m3u8", "https://i.imgur.com/qBmomnF.png"),
    ("tv-france24-en", "France 24 English 1080p", "en", "电视 · 欧美英语", "https://live.france24.com/hls/live/2037218-b/F24_EN_HI_HLS/master_5000.m3u8", ""),
    ("tv-trt-world", "TRT World 国际新闻 1080p", "en", "电视 · 欧美英语", "https://dash2.antik.sk/live/test_trt_world_atktv/playlist.m3u8", ""),
    ("tv-wion-hd", "WION 国际英语新闻 1080p", "en", "电视 · 欧美英语", "https://d7x8z4yuq42qn.cloudfront.net/index_7.m3u8", "https://dtil.tmsimg.com/assets/s144087_ld_h15_aa.png"),
    ("tv-arirang-hd", "Arirang TV 韩国阿里郎 HD", "en", "电视 · 欧美英语", "https://dash3.antik.sk/live/test_arirang/playlist.m3u8", "https://i.imgur.com/kk2MdNC.png"),
    ("tv-rt-hd", "RT 国际英语新闻 1080p", "en", "电视 · 欧美英语", "https://wisewatchoott.wiseplayout.com/RT/master.m3u8", "https://dtil.tmsimg.com/assets/s142401_ld_h15_aa.png"),
    ("tv-en-brit-asia-tv", "Brit Asia TV (英国) 1080p", "en", "电视 · 欧美英语", "https://hls.autopo.st/hls/britasiatv/index.m3u8", ""),
    ("tv-en-6-wise-tv", "6 Wise Tv (美国) HD", "en", "电视 · 欧美英语", "https://edge.enhdtv.com/8150/index.m3u8", ""),
    ("tv-en-abhp-tv", "ABHP TV (美国) HD", "en", "电视 · 欧美英语", "https://vietprocast.app/hls/abhp/index.m3u8", ""),
    ("tv-qvc-jp", "QVC Japan 日本直播 1080p", "ja", "电视 · 日韩频道", "https://d1flvb4iqlercm.cloudfront.net/live/live_1080p_2nd.m3u8", "https://i.imgur.com/6TWUVrh.png"),
    ("tv-della-jp", "DellaTV Japan 日本频道 HD", "ja", "电视 · 日韩频道", "https://183.giatvcdn.com/giatvplayout7/giatv-211474/playlist.m3u8", "https://i.imgur.com/6lvQ3Xz.png"),
    ("tv-mbc-kr", "MBC America 韩国频道 HD", "ko", "电视 · 日韩频道", "https://cdn-us-east-prod-ingest-infra-dacast-com.akamaized.net/624ff8f9-db18-da92-4d42-896fa2ff3eb3/source/index.m3u8", ""),
    ("tv-abn-kr", "ABN Korea 韩国综合 HD", "ko", "电视 · 日韩频道", "https://vod2.abn.co.kr/IPHONE/abn.m3u8", ""),
    ("tv-ja-gaki-no-tsukai", "Gaki no Tsukai 日本 HD", "ja", "电视 · 日韩频道", "https://hamada.gaki-no-tsukai.stream/hls/test.m3u8", ""),
    ("tv-ko-lotte-home-shopping", "Lotte Home Shopping 韩国 HD", "ko", "电视 · 日韩频道", "https://pchlslivesw.lotteimall.com/live/livestream/lotteimalllive_mp4.m3u8", ""),
    ("tv-ko-lotte-onetv", "Lotte OneTV 韩国 HD", "ko", "电视 · 日韩频道", "https://onetvhlslive.lotteimall.com/lotteonetvlive/lotteonetvlive.mp4.m3u8", ""),
    ("tv-france24-fr", "France 24 Français 1080p", "fr", "电视 · 欧洲频道", "https://live.france24.com/hls/live/2037179-b/F24_FR_HI_HLS/master_5000.m3u8", ""),
    ("tv-7info-fr", "7 Info 法国新闻 HD", "fr", "电视 · 欧洲频道", "https://video1.getstreamhosting.com:1936/8042/8042/playlist.m3u8", "https://i.imgur.com/jcl1nNR.png"),
    ("tv-cgtn-fr", "CGTN Français 法语 1080p", "fr", "电视 · 欧洲频道", "http://espanol-liveali.cgtn.com/hls/LSveOGBaBw41Ea7ukkVAUdKQ220802LSTexu6xAuFH8VZNBLE1ZNEa220802cd.m3u8", "https://tb.zbds.top/logo/CGTN法语.png"),
    ("tv-france24-es", "France 24 Español 1080p", "es", "电视 · 欧洲频道", "https://live.france24.com/hls/live/2037220-b/F24_ES_HI_HLS/master_5000.m3u8", ""),
    ("tv-canaria-es", "Televisión Canaria 西班牙 1080p", "es", "电视 · 欧洲频道", "https://rtvclive.flumotion.cloud/rtvc1live/smil:channel1PRG.smil/playlist.m3u8", "https://i.imgur.com/68LNS8e.png"),
    ("tv-cgtn-es", "CGTN Español 西语 1080p", "es", "电视 · 欧洲频道", "https://0472.org/hls/cgtnx.m3u8", "https://tb.zbds.top/logo/CGTN西语.png"),
    ("tv-it-rai-1", "Rai 1 (意大利) HD", "it", "电视 · 欧洲频道", "https://mediapolis.rai.it/relinker/relinkerServlet.htm?cont=2606803&output=7&forceUserAgent=rainet/4.0.5", "https://i.imgur.com/CAx7yRm.png"),
    ("tv-it-rai-2", "Rai 2 (意大利) HD", "it", "电视 · 欧洲频道", "https://mediapolis.rai.it/relinker/relinkerServlet.htm?cont=308718&output=7&forceUserAgent=rainet/4.0.5", "https://i.imgur.com/zA0PTcs.png"),
    ("tv-it-rai-3", "Rai 3 (意大利) HD", "it", "电视 · 欧洲频道", "https://mediapolis.rai.it/relinker/relinkerServlet.htm?cont=308709&output=7&forceUserAgent=rainet/4.0.5", "https://i.imgur.com/9kuQCIi.png"),
    ("tv-it-rai-4", "Rai 4 (意大利) HD", "it", "电视 · 欧洲频道", "https://mediapolis.rai.it/relinker/relinkerServlet.htm?cont=746966&output=7&forceUserAgent=rainet/4.0.5", "https://i.imgur.com/XFkZRfv.png"),
    ("tv-it-rai-5", "Rai 5 (意大利) HD", "it", "电视 · 欧洲频道", "https://mediapolis.rai.it/relinker/relinkerServlet.htm?cont=395276&output=7&forceUserAgent=rainet/4.0.5", "https://i.imgur.com/Leu2zTO.png"),
    ("tv-it-rai-movie", "Rai Movie (意大利) HD", "it", "电视 · 欧洲频道", "https://mediapolis.rai.it/relinker/relinkerServlet.htm?cont=747002&output=7&forceUserAgent=rainet/4.0.5", "https://i.imgur.com/RKpO8CE.png"),
    ("tv-de-3sat", "3sat (德国) HD", "de", "电视 · 欧洲频道", "https://dash4.antik.sk/live/test_drei_sat_tizen/playlist.m3u8", ""),
    ("tv-es-ahora-tv", "Ahora TV (西班牙) 1080p", "es", "电视 · 欧洲频道", "https://tv.mediacp.eu/hls/ahoratv/ahoratv.m3u8", ""),
    ("tv-es-a-nove-tv", "A Nove TV (西班牙) HD", "es", "电视 · 欧洲频道", "https://cloud.streamingconnect.tv/hls/anove/anove.m3u8", ""),
];

/// Verified HTTPS Chinese regional & national FM radio streams harvested from `fanmingming/live`.
const EXTRA_CHINA_RADIO: [(&str, &str, &str, &str); 36] = [
    ("cn-fm-01", "CRI环球资讯广播", "https://satellitepull.cnr.cn/live/wxhqzx01/playlist.m3u8", "https://live.fanmingming.com/radio/环球资讯广播.png"),
    ("cn-fm-02", "上海第一财经广播", "https://satellitepull.cnr.cn/live/wx32dycjgb/playlist.m3u8", "https://upload.ajmide.com/p/image/202101/14/142407-nN2AikHyrt1610609292338_1915x1915.jpg"),
    ("cn-fm-03", "上海长三角之声", "https://satellitepull.cnr.cn/live/wx32dfgbdt/playlist.m3u8", "https://live.fanmingming.com/radio/长三角之声.png"),
    ("cn-fm-04", "浙江之声", "https://satellitepull.cnr.cn/live/wxzjzs/playlist.m3u8", "https://live.fanmingming.com/radio/浙江之声.png"),
    ("cn-fm-05", "浙江交通之声", "https://satellitepull.cnr.cn/live/wxzjjtgb/playlist.m3u8", "https://live.fanmingming.com/radio/浙江交通之声.png"),
    ("cn-fm-06", "浙江城市之声", "https://satellitepull.cnr.cn/live/wxzjcszs/playlist.m3u8", "https://live.fanmingming.com/radio/浙江城市之声.png"),
    ("cn-fm-07", "浙江经济广播", "https://satellitepull.cnr.cn/live/wxzjjjgb/playlist.m3u8", "https://live.fanmingming.com/radio/浙江经济广播.png"),
    ("cn-fm-08", "浙江旅游之声", "https://satellitepull.cnr.cn/live/wxzj1045/playlist.m3u8", "https://live.fanmingming.com/radio/浙江旅游之声.png"),
    ("cn-fm-09", "浙江民生资讯广播", "https://satellitepull.cnr.cn/live/wxzjmsgb/playlist.m3u8", "https://live.fanmingming.com/radio/浙江民生广播.png"),
    ("cn-fm-10", "江苏新闻综合广播", "https://satellitepull.cnr.cn/live/wx32jsxwzhgb/playlist.m3u8", "https://live.fanmingming.com/radio/江苏新闻综合广播.png"),
    ("cn-fm-11", "江苏文艺广播", "https://satellitepull.cnr.cn/live/wx32jswygb/playlist.m3u8", "https://live.fanmingming.com/radio/江苏文艺广播.png"),
    ("cn-fm-12", "江苏财经广播", "https://satellitepull.cnr.cn/live/wx32jscjgb/playlist.m3u8", "https://live.fanmingming.com/radio/江苏财经广播.png"),
    ("cn-fm-13", "江苏故事广播", "https://satellitepull.cnr.cn/live/wx32jsgsgb/playlist.m3u8", "https://live.fanmingming.com/radio/江苏故事广播.png"),
    ("cn-fm-14", "湖北之声", "https://satellitepull.cnr.cn/live/wx32hubzsgb/playlist.m3u8", "https://live.fanmingming.com/radio/湖北之声.png"),
    ("cn-fm-15", "楚天交通广播", "https://satellitepull.cnr.cn/live/wx32hubctjtgb/playlist.m3u8", "https://live.fanmingming.com/radio/楚天交通广播.png"),
    ("cn-fm-16", "安徽之声", "https://satellitepull.cnr.cn/live/wxahxxgb/playlist.m3u8", "https://live.fanmingming.com/radio/安徽之声.png"),
    ("cn-fm-17", "安徽交通广播", "https://satellitepull.cnr.cn/live/wxahjtgb/playlist.m3u8", "https://live.fanmingming.com/radio/安徽交通广播.png"),
    ("cn-fm-18", "安徽经济广播", "https://satellitepull.cnr.cn/live/wxahjjgb/playlist.m3u8", "https://live.fanmingming.com/radio/安徽经济广播.png"),
    ("cn-fm-20", "山东交通广播", "https://satellitepull.cnr.cn/live/wxsdjtgb/playlist.m3u8", "https://live.fanmingming.com/radio/山东交通广播.png"),
    ("cn-fm-21", "山东经济广播", "https://satellitepull.cnr.cn/live/wxsdjjgb/playlist.m3u8", "https://live.fanmingming.com/radio/山东经济广播.png"),
    ("cn-fm-22", "山东体育休闲广播", "https://satellitepull.cnr.cn/live/wxsdtyxxgb/playlist.m3u8", "https://live.fanmingming.com/radio/山东体育休闲广播.png"),
    ("cn-fm-23", "福建都市广播·私家车987", "https://satellitepull.cnr.cn/live/wx32fjdndsgb/playlist.m3u8", "https://live.fanmingming.com/radio/福建都市广播.png"),
    ("cn-fm-24", "福建东南广播", "https://satellitepull.cnr.cn/live/wx32fjdngb/playlist.m3u8", "https://live.fanmingming.com/radio/福建东南广播.png"),
    ("cn-fm-25", "陕西新闻广播", "https://satellitepull.cnr.cn/live/wxsxxxwgb/playlist.m3u8", "https://live.fanmingming.com/radio/陕西新闻广播.png"),
    ("cn-fm-26", "陕西交通广播", "https://satellitepull.cnr.cn/live/wxsxxjtgb/playlist.m3u8", "https://live.fanmingming.com/radio/陕西交通广播.png"),
    ("cn-fm-27", "陕西经济广播·896汽车调频", "https://satellitepull.cnr.cn/live/wxsxxjjgb/playlist.m3u8", "https://live.fanmingming.com/radio/陕西经济广播.png"),
    ("cn-fm-28", "四川交通广播", "https://satellitepull.cnr.cn/live/wxscjtgb/playlist.m3u8", "https://live.fanmingming.com/radio/四川交通广播.png"),
    ("cn-fm-29", "河南新闻广播", "https://stream.hndt.com/live/xinwen/playlist.m3u8", "https://live.fanmingming.com/radio/河南新闻广播.png"),
    ("cn-fm-30", "河南交通广播", "https://stream.hndt.com/live/jiaotong/playlist.m3u8", "https://live.fanmingming.com/radio/河南交通广播.png"),
    ("cn-fm-31", "河南音乐广播", "https://stream.hndt.com/live/yinyue/playlist.m3u8", "https://live.fanmingming.com/radio/河南音乐广播.png"),
    ("cn-fm-32", "My Radio", "https://stream.hndt.com/live/yingshi/playlist.m3u8", "https://live.fanmingming.com/radio/My%20Radio.png"),
    ("cn-fm-33", "Big Radio", "https://stream.hndt.com/live/gudian/playlist.m3u8", "https://live.fanmingming.com/radio/Big%20Radio.jpg"),
    ("cn-fm-34", "私家车999", "https://stream.hndt.com/live/sijiache/playlist.m3u8", "https://live.fanmingming.com/radio/私家车999.png"),
    ("cn-fm-35", "河北综合广播", "https://satellitepull.cnr.cn/live/wxhebzhgb/playlist.m3u8", "https://live.fanmingming.com/radio/河北综合广播.png"),
    ("cn-fm-36", "河北交通广播", "https://satellitepull.cnr.cn/live/wxhebjtgb/playlist.m3u8", "https://live.fanmingming.com/radio/河北交通广播.png"),
    ("cn-fm-37", "河北文艺广播", "https://satellitepull.cnr.cn/live/wxhebwygb/playlist.m3u8", "https://live.fanmingming.com/radio/河北文艺广播.png"),
];

/// Renders Zap's built-in curated 4K/HD Live TV + Chinese FM & 6 mood radio channels into one `#EXTM3U` pack.
#[must_use]
pub fn render_curated_pack_m3u() -> String {
    let mut out = format!("#EXTM3U url-tvg=\"{DEFAULT_PUBLIC_EPG_URL}\"\n");
    for (id, name, lang, group, url, logo) in CURATED_HD_TV {
        push_video_channel(&mut out, id, name, lang, group, url, logo);
    }
    for station in china_curated_stations() {
        push_station(&mut out, &station, "电台 · 中文精选");
    }
    for (id, name, url, logo) in EXTRA_CHINA_RADIO {
        push_raw_radio(&mut out, id, name, "电台 · 中文精选", url, logo);
    }
    let moods = [
        RadioMood::Focus,
        RadioMood::Unwind,
        RadioMood::Jazz,
        RadioMood::Classical,
        RadioMood::Energy,
        RadioMood::World,
    ];
    for mood in moods {
        let group = format!("电台 · {} ({})", mood.label_zh(), mood.label_en());
        for station in curated_for_mood(mood) {
            if !station.id.starts_with("cn-") {
                push_station(&mut out, &station, &group);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::render_curated_pack_m3u;

    #[test]
    fn curated_pack_parses_cleanly_through_iptv_providers_m3u() {
        let m3u = render_curated_pack_m3u();
        assert!(m3u.starts_with("#EXTM3U url-tvg=\"https://epg.pw/xmltv/epg_CN.xml.gz\"\n"));
        assert!(m3u.contains("tvg-name=\"CCTV13\""));
        assert!(m3u.contains("tvg-name=\"湖南卫视\""));
        assert!(m3u.contains("tvg-language=\"zh\""));
        assert!(m3u.contains("tvg-language=\"en\""));
        assert!(m3u.contains("tvg-language=\"ja\""));
        assert!(m3u.contains("tvg-language=\"ko\""));
        assert!(m3u.contains("tvg-language=\"de\""));
        assert!(m3u.contains("tvg-language=\"it\""));
        let parsed = iptv_providers::m3u::parse_m3u(&m3u);
        assert!(parsed.error.is_none());
        assert_eq!(
            parsed.header.epg_urls,
            vec!["https://epg.pw/xmltv/epg_CN.xml.gz"]
        );
        assert!(
            parsed.channels.items.len() >= 140,
            "expected curated pack to yield >= 140 verified channels, got {}",
            parsed.channels.items.len()
        );
        assert!(parsed.groups.iter().any(|g| g.name.contains("央视与卫视")));
        assert!(parsed.groups.iter().any(|g| g.name.contains("电影与武侠")));
        assert!(parsed.groups.iter().any(|g| g.name.contains("中文精选")));
    }
}
