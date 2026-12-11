//! Shared controls on a 24-unit grid. Primary player icons use Lucide's ISC-licensed
//! line paths; remaining application-specific icons retain their original drawings.

use nsh_core::element::ImageSrc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Volume,
    Listen,
    Muted,
    Rewind,
    Play,
    Pause,

    Sort,
    Trash,
    Forward,
    Star,
    StarFilled,
    Subtitles,
    Info,
    PictureSize,
    ChannelList,
    Multiview,
    Cast,
    /// A screen with a solid triangle rising into its open lower edge, the
    /// familiar AirPlay shape (Apple's system menu): Patina's own drawing,
    /// beside Cast's signal arcs.
    AirPlay,
    PictureInPicture,
    /// Two windows, one in front of the other (New window): unlike
    /// picture in picture's single frame with a smaller picture inside.
    NewWindow,
    Guide,
    Archive,
    FullScreen,
    ExitFullScreen,
    /// A cross (multiview's remove).
    Close,
    /// A window with an arrow into it (picture in picture back to the app).
    BackToApp,
    /// Three dots in a row (a menu's visible way in for touch and pointer).
    More,
    /// Skip to the next channel (▶|, as Ch+).
    ChannelNext,
    /// Skip to the previous channel (|◀, as Ch−).
    ChannelPrevious,
}

/// Strokes and fills, as SVG markup.
fn body(icon: Icon) -> &'static str {
    match icon {
        Icon::Cast => {
            "<path d='M3 7.5V6a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2h-4'/>\
             <path d='M3 11a9 9 0 0 1 9 9M3 15.5a4.5 4.5 0 0 1 4.5 4.5'/>\
             <circle cx='3' cy='20' r='1.25' fill='currentColor' stroke='none'/>"
        }
        Icon::AirPlay => {
            "<path d='M7 17H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-2'/>\
             <path fill='currentColor' stroke-width='1' d='M12 14l5 6.5H7z'/>"
        }
        Icon::Volume => {
            "<path d='M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z'/><path d='M16 9a5 5 0 0 1 0 6M19.364 18.364a9 9 0 0 0 0-12.728'/>"
        }
        // A player window with a waveform identifies the audio source.
        Icon::Listen => {
            "<rect x='2' y='4' width='20' height='16' rx='2'/><path d='M5 12h3l2-4 3 8 2-4h4'/>"
        }
        Icon::Muted => {
            "<path d='M11 4.702a.7.7 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.7.7 0 0 0 11 19.298z'/><path d='m16.5 14.5 5-5m-5 0 5 5'/>"
        }
        Icon::Rewind => {
            "<path fill='currentColor' stroke='none' d='M11.5 6v12L3 12zM21 6v12l-8.5-6z'/>"
        }
        Icon::Play => {
            "<path d='M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z'/>"
        }
        Icon::Sort => "<path d='M4 6h16M4 12h11M4 18h6'/>",
        Icon::Trash => "<path d='M4 6h16M9 6V3h6v3M6 6l1 15h10l1-15M10 10v7M14 10v7'/>",
        Icon::Pause => {
            "<rect x='14' y='3' width='5' height='18' rx='1'/><rect x='5' y='3' width='5' height='18' rx='1'/>"
        }
        Icon::Forward => {
            "<path fill='currentColor' stroke='none' d='M12.5 6v12L21 12zM3 6v12l8.5-6z'/>"
        }
        Icon::Star => {
            "<path d='M12 3.5l2.6 5.4 5.9.8-4.3 4.1 1 5.8L12 16.8l-5.2 2.8 1-5.8-4.3-4.1 5.9-.8z'/>"
        }
        Icon::StarFilled => {
            "<path fill='currentColor' d='M12 3.5l2.6 5.4 5.9.8-4.3 4.1 1 5.8L12 16.8l-5.2 2.8 1-5.8-4.3-4.1 5.9-.8z'/>"
        }
        Icon::Subtitles => {
            "<rect width='18' height='14' x='3' y='5' rx='2' ry='2'/><path d='M7 15h4m4 0h2M7 11h2m4 0h4'/>"
        }
        Icon::Info => {
            "<circle cx='12' cy='12' r='9'/>\
             <path d='M12 11v6'/><circle fill='currentColor' stroke='none' cx='12' cy='7.5' r='1.3'/>"
        }
        Icon::PictureSize => {
            "<rect x='2.5' y='5' width='19' height='14' rx='2'/>\
             <path d='M6 11V8.5h3M18 13v2.5h-3'/>"
        }
        Icon::ChannelList => {
            "<path d='M8 6.5h13M8 12h13M8 17.5h13'/>\
             <circle fill='currentColor' stroke='none' cx='4' cy='6.5' r='1.3'/>\
             <circle fill='currentColor' stroke='none' cx='4' cy='12' r='1.3'/>\
             <circle fill='currentColor' stroke='none' cx='4' cy='17.5' r='1.3'/>"
        }
        Icon::Multiview => {
            "<rect x='3' y='4' width='8' height='7' rx='1.5'/><rect x='13' y='4' width='8' height='7' rx='1.5'/>\
             <rect x='3' y='13' width='8' height='7' rx='1.5'/><rect x='13' y='13' width='8' height='7' rx='1.5'/>"
        }
        Icon::PictureInPicture => {
            "<rect x='2' y='4' width='20' height='16' rx='2'/><rect x='12' y='11' width='8' height='7' rx='1' fill='currentColor'/>"
        }
        Icon::NewWindow => {
            "<path d='M7 9V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-2'/>\
             <rect x='3' y='9' width='14' height='11' rx='2'/><path d='M3 13h14'/>"
        }
        Icon::Guide => {
            "<rect x='3' y='4' width='18' height='16' rx='2'/>\
             <path d='M3 9h18M3 14.5h18M9 9v11M15 14.5V20'/>"
        }
        Icon::Archive => "<path d='M3 4h18v5H3zM5 9v11h14V9m-9 5h4'/>",
        Icon::FullScreen => {
            "<path d='M8 3H5a2 2 0 0 0-2 2v3M21 8V5a2 2 0 0 0-2-2h-3M3 16v3a2 2 0 0 0 2 2h3M16 21h3a2 2 0 0 0 2-2v-3'/>"
        }
        Icon::ExitFullScreen => {
            "<path d='M8 3v3a2 2 0 0 1-2 2H3M21 8h-3a2 2 0 0 1-2-2V3M3 16h3a2 2 0 0 1 2 2v3M16 21v-3a2 2 0 0 1 2-2h3'/>"
        }
        Icon::Close => "<path d='M6 6l12 12M18 6L6 18'/>",
        Icon::BackToApp => {
            "<rect x='2' y='4' width='20' height='16' rx='2'/><path d='M16 15L9 8M9 13V8h5'/>"
        }
        Icon::More => {
            "<circle cx='12' cy='12' r='1'/><circle cx='19' cy='12' r='1'/><circle cx='5' cy='12' r='1'/>"
        }
        Icon::ChannelNext => {
            "<path fill='currentColor' stroke='none' d='M6 6v12l8.5-6zM16 6h2v12h-2z'/>"
        }
        Icon::ChannelPrevious => {
            "<path fill='currentColor' stroke='none' d='M6 6h2v12H6zM9.5 12L18 6v12z'/>"
        }
    }
}

pub fn src(icon: Icon) -> ImageSrc {
    ImageSrc::svg_markup(&format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' width='24' height='24' \
         fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' \
         stroke-linejoin='round'>{}</svg>",
        body(icon)
    ))
}

/// A 24-unit line drawing for navigation rail items in the text color.
pub(crate) fn rail(item: iptv_presentation::browse::RailItem) -> ImageSrc {
    use iptv_presentation::browse::RailItem;
    let body = match item {
        RailItem::Search => "<circle cx='10.5' cy='10.5' r='6'/><path d='M15 15l5.5 5.5'/>",
        RailItem::Tv => "<rect x='3' y='5' width='18' height='12' rx='2'/><path d='M8 21h8'/>",
        RailItem::Discover => {
            "<circle cx='12' cy='12' r='9'/><polygon points='16.24 7.76 14.12 14.12 7.76 16.24 9.88 9.88 16.24 7.76'/>"
        }
        RailItem::Continue => "<path d='M12 3a9 9 0 1 1-8.5 6'/><path d='M10 8.5v7l5.5-3.5z'/>",
        RailItem::Recent => {
            "<rect x='3' y='7' width='13' height='13' rx='2'/><path d='M19 2v7M15.5 5.5h7'/>"
        }
        RailItem::Movies => {
            "<rect x='3' y='9' width='18' height='12' rx='1.5'/><path d='M3 9l2-6h17l-2 6M7 3l4 6M14 3l4 6M3 14h18'/>"
        }
        RailItem::Shows => {
            "<rect x='3' y='7' width='18' height='13' rx='2'/><path d='M8 3l4 4 4-4'/>"
        }
        RailItem::Settings => {
            "<circle cx='12' cy='12' r='3.5'/><path d='M12 2v4M12 18v4M2 12h4M18 12h4M4.9 4.9l2.8 2.8M16.3 16.3l2.8 2.8M4.9 19.1l2.8-2.8M16.3 7.7l2.8-2.8'/>"
        }
    };
    ImageSrc::svg_markup(&format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' width='24' height='24' \
         fill='none' stroke='currentColor' stroke-width='1.8' stroke-linecap='round' \
         stroke-linejoin='round'>{body}</svg>"
    ))
}
