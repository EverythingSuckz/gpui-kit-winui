//! The browser has no Segoe UI or Segoe Fluent Icons to draw with, and gpui's web
//! text system only uses fonts loaded into it. These stand in: Selawik, Microsoft's
//! open Segoe UI substitute (OFL), and an icon font built from Fluent UI System
//! Icons (MIT) at Segoe's codepoints by `scripts/web_icons.py`.

use std::borrow::Cow;

use gpui_kit::App;

pub(crate) const TEXT_FAMILY: &str = "Selawik";
pub(crate) const ICON_FAMILY: &str = "gpui-kit-winui Icons";

pub(crate) fn load_fonts(cx: &mut App) {
    let fonts: Vec<Cow<'static, [u8]>> = vec![
        Cow::Borrowed(include_bytes!("../assets/web/selawk.ttf")),
        Cow::Borrowed(include_bytes!("../assets/web/selawksb.ttf")),
        Cow::Borrowed(include_bytes!("../assets/web/selawkb.ttf")),
        Cow::Borrowed(include_bytes!("../assets/web/selawkl.ttf")),
        Cow::Borrowed(include_bytes!("../assets/web/winui-icons.ttf")),
    ];
    cx.text_system().add_fonts(fonts).expect("the bundled web fonts parse");
}
