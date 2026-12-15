use gpui_kit::{App, Window, WindowAppearance, WindowBackgroundAppearance};

use crate::ActiveWinUiTheme as _;

/// What a WinUI window asks for as `WindowOptions::window_background`: Mica,
/// the material WinUI apps sit on. Draw the root transparent so it shows.
pub const BACKDROP: WindowBackgroundAppearance = WindowBackgroundAppearance::MicaBackdrop;

/// Tells the window manager whether the window's frame and Mica tint are dark,
/// to match the WinUI theme rather than the system one. [`crate::TitleBar`]
/// calls this for you.
pub fn sync_window_frame(window: &mut Window, cx: &mut App) {
    let dark = cx.winui().is_dark();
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
fn set_dark(window: &Window, dark: bool) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::HWND;
    use windows::core::BOOL;
    use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
    let Ok(handle) = HasWindowHandle::window_handle(window) else { return };
    let RawWindowHandle::Win32(h) = handle.as_raw() else { return };
    let value = BOOL::from(dark);
    // SAFETY: a live window handle and a BOOL-sized attribute
    unsafe {
        let _ = DwmSetWindowAttribute(
            HWND(h.hwnd.get() as *mut _),
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &value as *const _ as *const _,
            std::mem::size_of::<BOOL>() as u32,
        );
    }
}

#[cfg(not(windows))]
fn set_dark(_: &Window, _: bool) {}
