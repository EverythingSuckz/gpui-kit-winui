//! The browser has no Segoe UI or Segoe Fluent Icons to draw with, and gpui's web
//! text system only uses fonts loaded into it. These stand in: Selawik, Microsoft's
//! open Segoe UI substitute (OFL), and an icon font built from Fluent UI System
//! Icons (MIT) at Segoe's codepoints by `scripts/web_icons.py`.

use std::borrow::Cow;

use gpui_kit::App;

pub(crate) const TEXT_FAMILY: &str = "Selawik";
pub(crate) const ICON_FAMILY: &str = "gpui-kit-winui Icons";

/// The text family's fonts by weight.
pub(crate) const TEXT: [(u32, &[u8]); 4] = [
    (400, include_bytes!("../assets/web/selawk.ttf")),
    (600, include_bytes!("../assets/web/selawksb.ttf")),
    (700, include_bytes!("../assets/web/selawkb.ttf")),
    (300, include_bytes!("../assets/web/selawkl.ttf")),
];

pub(crate) const ICONS: &[u8] = include_bytes!("../assets/web/winui-icons.ttf");

pub(crate) fn load_fonts(cx: &mut App) {
    let mut fonts: Vec<Cow<'static, [u8]>> = TEXT.iter().map(|(_, font)| Cow::Borrowed(*font)).collect();
    fonts.push(Cow::Borrowed(ICONS));
    cx.text_system().add_fonts(fonts).expect("the bundled web fonts parse");
}
