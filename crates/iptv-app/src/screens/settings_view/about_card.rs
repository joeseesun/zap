// [INPUT]: depends on `nsh_core::prelude`, `Kit`, `TouchHook`, `crate::kit::content_image::{about_reward_qr_src, about_wechat_qr_src, zap_logo_src}`, `crate::kit::fonts::EDITORIAL_SANS`, `crate::kit::i18n::tr`, `crate::kit::ui_kit::APP_NAME`, and `crate::theme`.
// [OUTPUT]: exports `about_card` — SubCast-inspired About card with Zap identity, quick links (GitHub, Issues, Qiaomu Blog, Next Token Podcast, X @vista8), WeChat Official Account QR, WeChat Reward QR, and AGPL-3.0 open-source lineage notice.
// [POS]: desktop About settings card under `crates/iptv-app/src/screens/settings_view`.
// [PROTOCOL]: Update this header on change, then check ../../../../../GEMINI.md

use nsh_core::element::ImageSrc;
use nsh_core::prelude::*;

use super::WHITE;
use crate::kit::content_image::{about_reward_qr_src, about_wechat_qr_src, zap_logo_src};
use crate::kit::facts::{Kit, TouchHook};
use crate::kit::fonts::EDITORIAL_SANS;
use crate::kit::i18n::tr;
use crate::kit::ui_kit::APP_NAME;
use crate::theme::{
    BRIGHT_TEXT, GLASS_TOP_ALPHA, RADIUS_CARD, RADIUS_PILL, RESTING_ALPHA, SURFACE_BORDER_ALPHA,
    TEXT_SECONDARY_ALPHA, ZAP_CYAN,
};
use crate::tint;

fn link_pill(touch: TouchHook, label: fn() -> &'static str, url: &'static str) -> impl IntoElement {
    view()
        .role(AccessibilityRole::Button)
        .accessible(true)
        .label(move || label().to_owned())
        .cursor(Cursor::Pointer)
        .px(px(12.0))
        .py(px(6.5))
        .rounded(px(RADIUS_PILL))
        .border(px(1.0))
        .border_color(tint(WHITE, SURFACE_BORDER_ALPHA))
        .bg(tint(WHITE, RESTING_ALPHA))
        .hover(|s| {
            s.border_color(tint(ZAP_CYAN, 0x99))
                .bg(tint(ZAP_CYAN, 0x16))
        })
        .on_press(move || {
            touch.notify();
            crate::host::open_external_url(url);
        })
        .child(
            text(label)
                .font_family(EDITORIAL_SANS)
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(12.0))
                .text_color(rgb(BRIGHT_TEXT)),
        )
}

fn qr_card(
    src: ImageSrc,
    title: fn() -> &'static str,
    subtitle: fn() -> &'static str,
) -> impl IntoElement {
    view()
        .flex_1()
        .min_w(px(210.0))
        .p(px(16.0))
        .rounded(px(12.0))
        .border(px(1.0))
        .border_color(tint(WHITE, 0x14))
        .bg(tint(WHITE, 0x05))
        .items_center()
        .gap(px(10.0))
        .child(
            view()
                .p(px(8.0))
                .rounded(px(12.0))
                .bg(rgb(WHITE))
                .child(
                    image(src)
                        .w(px(128.0))
                        .h(px(128.0))
                        .object_fit(ResizeMode::Contain),
                ),
        )
        .child(
            text(title)
                .font_family(EDITORIAL_SANS)
                .font_weight(FontWeight::BOLD)
                .text_size(px(13.5))
                .text_color(rgb(BRIGHT_TEXT)),
        )
        .child(
            text(subtitle)
                .font_family(EDITORIAL_SANS)
                .text_size(px(11.5))
                .text_color(tint(WHITE, TEXT_SECONDARY_ALPHA)),
        )
}

/// SubCast-inspired About Zap card with brand hero, external links, WeChat QR & Reward QR.
pub(super) fn about_card(kit: Kit, touch: TouchHook) -> impl IntoElement {
    let version = concat!("v", env!("CARGO_PKG_VERSION"));
    view()
        .test_id("settings-about-card")
        .rounded(px(RADIUS_CARD))
        .border(px(1.0))
        .border_color(tint(WHITE, GLASS_TOP_ALPHA))
        .bg(move || rgb(kit.with_theme(|t| t.background.panel)))
        .px(px(20.0))
        .py(px(18.0))
        .gap(px(16.0))
        // Hero header
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(14.0))
                .child(
                    image(move || zap_logo_src())
                        .w(px(58.0))
                        .h(px(58.0))
                        .object_fit(ResizeMode::Contain),
                )
                .child(
                    view()
                        .flex_1()
                        .gap(px(4.0))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    text(APP_NAME)
                                        .font_family(EDITORIAL_SANS)
                                        .font_weight(FontWeight::BOLD)
                                        .text_size(px(19.0))
                                        .text_color(rgb(BRIGHT_TEXT)),
                                )
                                .child(
                                    view()
                                        .px(px(8.0))
                                        .py(px(2.0))
                                        .rounded(px(RADIUS_PILL))
                                        .bg(tint(ZAP_CYAN, 0x22))
                                        .border(px(1.0))
                                        .border_color(tint(ZAP_CYAN, 0x55))
                                        .child(
                                            text(version)
                                                .font_family(EDITORIAL_SANS)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_size(px(11.0))
                                                .text_color(rgb(ZAP_CYAN)),
                                        ),
                                ),
                        )
                        .child(
                            text(move || tr("Global TV, Radio & Real-time Bilingual Subtitles"))
                                .font_family(EDITORIAL_SANS)
                                .text_size(px(12.5))
                                .text_color(tint(WHITE, TEXT_SECONDARY_ALPHA)),
                        ),
                ),
        )
        // Quick links
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(8.0))
                .child(link_pill(
                    touch,
                    || tr("Source Code"),
                    "https://github.com/joeseesun/zap",
                ))
                .child(link_pill(
                    touch,
                    || tr("Report Issue"),
                    "https://github.com/joeseesun/zap/issues",
                ))
                .child(link_pill(
                    touch,
                    || tr("Qiaomu Blog"),
                    "https://blog.qiaomu.ai",
                ))
                .child(link_pill(
                    touch,
                    || tr("Next Token Podcast"),
                    "https://nexttoken.tv",
                ))
                .child(link_pill(touch, || "X (@vista8)", "https://x.com/vista8")),
        )
        // Side-by-side WeChat Official Account & Reward QR codes
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(12.0))
                .child(qr_card(
                    about_wechat_qr_src(),
                    || tr("Follow WeChat Official Account"),
                    || tr("Search WeChat: 向阳乔木推荐看"),
                ))
                .child(qr_card(
                    about_reward_qr_src(),
                    || tr("Buy Me a Coffee"),
                    || tr("Scan with WeChat to support"),
                )),
        )
        // Open-source attribution footer
        .child(view().h(px(1.0)).bg(tint(WHITE, 0x10)))
        .child(
            text(move || {
                tr("Open-source under AGPL-3.0-only · Built on patina-iptv, qiaomu-radio & earshot")
            })
            .font_family(EDITORIAL_SANS)
            .text_size(px(11.5))
            .text_color(tint(WHITE, TEXT_SECONDARY_ALPHA)),
        )
}
