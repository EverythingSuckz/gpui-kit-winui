use gpui_kit::{App, Hsla, Window, WindowAppearance, WindowBackgroundAppearance, rgb};

use crate::tokens::ThemeVariant;
use crate::{ActiveWinUiTheme as _, WinUiTheme};

/// What a WinUI window asks for as `WindowOptions::window_background`: Mica,
/// the material WinUI apps sit on. Draw the root transparent so it shows.
pub const BACKDROP: WindowBackgroundAppearance = WindowBackgroundAppearance::MicaBackdrop;

/// WinUI's `Window.SystemBackdrop`: the material behind the window.
///
/// [`apply`](Self::apply) it when it changes, open the window with [`BACKDROP`]
/// so that it can be see-through, and fill the root with [`fill`](Self::fill).
/// The materials need Windows 11 22H2.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SystemBackdrop {
    None,
    /// `MicaBackdrop`: the desktop wallpaper, blurred.
    #[default]
    Mica,
    /// `MicaBackdrop` with `Kind="BaseAlt"`: more of the wallpaper's colour.
    MicaAlt,
    /// `DesktopAcrylicBackdrop`: what is behind the window, blurred.
    DesktopAcrylic,
    /// `DesktopAcrylicController` with `Kind = Base`: darker, with less colour.
    DesktopAcrylicBase,
    /// `DesktopAcrylicController` with `Kind = Thin`: more of what is behind shows.
    DesktopAcrylicThin,
}

impl SystemBackdrop {
    /// False if this system doesn't have the material; the window is then opaque.
    pub fn apply(self, window: &Window) -> bool {
        // gpui leaves the material before on; take it off first
        window.set_background_appearance(WindowBackgroundAppearance::Opaque);
        // DWM_SYSTEMBACKDROP_TYPE: none, main window, transient window, tabbed window
        let (appearance, kind) = match self {
            Self::None => (WindowBackgroundAppearance::Opaque, 1),
            Self::Mica => (WindowBackgroundAppearance::MicaBackdrop, 2),
            Self::MicaAlt => (WindowBackgroundAppearance::MicaAltBackdrop, 4),
            // gpui has no name for it
            Self::DesktopAcrylic | Self::DesktopAcrylicBase | Self::DesktopAcrylicThin => (WindowBackgroundAppearance::MicaBackdrop, 3),
        };
        window.set_background_appearance(appearance);
        let applied = set_backdrop_type(window, kind) || self == Self::None;
        if !applied {
            window.set_background_appearance(WindowBackgroundAppearance::Opaque);
        }
        applied
    }

    /// The colour the window's root needs over the material, in the theme around it.
    pub fn fill(self, window: &Window, cx: &App) -> Hsla {
        let dark = cx.winui().is_dark();
        let active = window.is_window_active();
        let tint = |color: u32, opacity: f32| Hsla::from(rgb(color)).opacity(opacity);
        match self {
            Self::None => rgb(if dark { 0x000000 } else { 0xffffff }).into(),
            // DWM's one acrylic is Thin; these tints over it were fitted to WinUI's other two
            Self::DesktopAcrylic => match (active, dark) {
                (true, true) => tint(0x0e0e0e, 0.61),
                (true, false) => tint(0xffffff, 0.7),
                (false, true) => tint(0x2c2c2c, 1.),
                (false, false) => tint(0xf9f9f9, 1.),
            },
            Self::DesktopAcrylicBase => match (active, dark) {
                (true, true) => tint(0x161616, 0.82),
                (true, false) => tint(0xffffff, 0.68),
                (false, true) => tint(0x1c1c1c, 1.),
                (false, false) => tint(0xeeeeee, 1.),
            },
            _ => gpui_kit::transparent_black(),
        }
    }
}

/// Tells the window manager whether the window's frame and Mica tint are dark,
/// to match the WinUI theme rather than the system one. [`crate::TitleBar`]
/// calls this for you.
pub fn sync_window_frame(window: &mut Window, cx: &mut App) {
    sync_window_frame_to(WinUiTheme::app(cx).variant, window, cx);
}

/// [`sync_window_frame`] for a window in a theme of its own.
pub fn sync_window_frame_to(theme: ThemeVariant, window: &mut Window, cx: &mut App) {
    let dark = WinUiTheme { variant: theme, ..WinUiTheme::app(cx).clone() }.is_dark();
    // gpui resets the flag to the system theme when that changes, so key the
    // cache on both
    let key = (dark, window.appearance());
    let last = window.use_state(cx, |_, _| None::<(bool, WindowAppearance)>);
    if *last.read(cx) == Some(key) {
        return;
    }
    last.update(cx, |l, _| *l = Some(key));
    set_dark(window, dark);
}

#[cfg(windows)]
pub(crate) fn hwnd(window: &Window) -> Option<windows::Win32::Foundation::HWND> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let RawWindowHandle::Win32(h) = HasWindowHandle::window_handle(window).ok()?.as_raw() else { return None };
    Some(windows::Win32::Foundation::HWND(h.hwnd.get() as *mut _))
}

#[cfg(windows)]
fn set_attribute(window: &Window, attribute: windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE, value: i32) -> bool {
    use windows::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    let Some(hwnd) = hwnd(window) else { return false };
    // SAFETY: a live window handle; both attributes used are four bytes
    unsafe { DwmSetWindowAttribute(hwnd, attribute, &value as *const _ as *const _, std::mem::size_of::<i32>() as u32).is_ok() }
}

#[cfg(windows)]
fn set_dark(window: &Window, dark: bool) {
    set_attribute(window, windows::Win32::Graphics::Dwm::DWMWA_USE_IMMERSIVE_DARK_MODE, dark.into());
}

#[cfg(windows)]
fn set_backdrop_type(window: &Window, kind: i32) -> bool {
    set_attribute(window, windows::Win32::Graphics::Dwm::DWMWA_SYSTEMBACKDROP_TYPE, kind)
}

#[cfg(not(windows))]
fn set_dark(_: &Window, _: bool) {}

#[cfg(not(windows))]
fn set_backdrop_type(_: &Window, _: i32) -> bool {
    false
}
