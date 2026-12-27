//! What WinUI's `AppWindow` does that gpui's `WindowOptions` and `Window`
//! don't: presenters, placement in device pixels, hiding, size limits, and a
//! title bar with `AppWindowTitleBar`'s colours.
//!
//! gpui already centres (`Bounds::centered`), goes full screen
//! (`Window::toggle_fullscreen`), minimizes, maximizes and opens modal windows
//! (`WindowKind::Dialog`). The window changes here need Windows and do nothing
//! elsewhere. They run after the current event, because the window reports each
//! one back to gpui at once.

use std::time::Duration;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, DevicePixels, ElementId, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce,
    SharedString, Size, Styled as _, Window, WindowAppearance, WindowControlArea, hsla, px, rgb,
};

use crate::ActiveWinUiTheme as _;
use crate::tokens::{ThemeVariant, keys};
use crate::visual::{CommonState, VisualState, track_pointer};
use crate::zoom::div;

const WS_POPUP: u32 = 0x8000_0000;
const WS_CAPTION: u32 = 0x00c0_0000;
const WS_BORDER: u32 = 0x0080_0000;
const WS_THICKFRAME: u32 = 0x0004_0000;
const WS_MINIMIZEBOX: u32 = 0x0002_0000;
const WS_MAXIMIZEBOX: u32 = 0x0001_0000;

/// WinUI's `OverlappedPresenter`: the chrome of an ordinary window.
///
/// Open the window resizable and minimizable with the system title bar
/// (`appears_transparent: false`), then [`apply`](Self::apply) this.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverlappedPresenter {
    pub is_always_on_top: bool,
    pub is_maximizable: bool,
    pub is_minimizable: bool,
    pub is_resizable: bool,
    has_border: bool,
    has_title_bar: bool,
}

impl Default for OverlappedPresenter {
    fn default() -> Self {
        Self {
            is_always_on_top: false,
            is_maximizable: true,
            is_minimizable: true,
            is_resizable: true,
            has_border: true,
            has_title_bar: true,
        }
    }
}

impl OverlappedPresenter {
    pub fn has_border(&self) -> bool {
        self.has_border
    }

    pub fn has_title_bar(&self) -> bool {
        self.has_title_bar
    }

    /// `SetBorderAndTitleBar`. A title bar needs a border (WinUI fails
    /// otherwise), so asking for one turns the border on.
    pub fn set_title_bar(&mut self, has_title_bar: bool) {
        self.has_title_bar = has_title_bar;
        self.has_border |= has_title_bar;
    }

    /// The other half: taking the border away takes the title bar with it.
    pub fn set_border(&mut self, has_border: bool) {
        self.has_border = has_border;
        self.has_title_bar &= has_border;
    }

    fn style(&self, current: u32) -> u32 {
        let mut style = current & !(WS_POPUP | WS_CAPTION | WS_THICKFRAME | WS_MAXIMIZEBOX | WS_MINIMIZEBOX);
        // an overlapped window gets a caption whether it asks or not; a popup doesn't
        style |= if self.has_title_bar { WS_CAPTION } else { WS_POPUP };
        if self.has_border && self.is_resizable {
            style |= WS_THICKFRAME;
        } else if self.has_border {
            style |= WS_BORDER;
        }
        if self.is_maximizable {
            style |= WS_MAXIMIZEBOX;
        }
        if self.is_minimizable {
            style |= WS_MINIMIZEBOX;
        }
        style
    }

    pub fn apply(&self, window: &Window, cx: &mut App) {
        let presenter = *self;
        AppWindow::of(window).run(cx, move |hwnd| {
            win32::set_style(hwnd, |style| presenter.style(style));
            win32::set_border(hwnd, presenter.has_border);
            win32::set_topmost(hwnd, presenter.is_always_on_top);
        });
    }
}

/// `CompactOverlaySize`, the initial size of a picture-in-picture window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CompactOverlaySize {
    #[default]
    Small,
    Medium,
    Large,
}

impl CompactOverlaySize {
    /// The share of the work area the window covers.
    pub fn fraction(self) -> f32 {
        match self {
            Self::Small => 0.05,
            Self::Medium => 0.15,
            Self::Large => 0.25,
        }
    }

    /// A window of that share, in the work area's proportions.
    pub fn size_in(self, work: Size<gpui_kit::Pixels>) -> Size<gpui_kit::Pixels> {
        let side = self.fraction().sqrt();
        Size { width: (work.width * side).round(), height: (work.height * side).round() }
    }
}

/// Bounds on how far a window can be resized.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SizeLimits {
    pub min: Option<Size<DevicePixels>>,
    pub max: Option<Size<DevicePixels>>,
    /// The sizes are of the client area rather than the whole window.
    pub client: bool,
}

/// A window, as far as the platform needs to know it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppWindow(Option<isize>);

impl AppWindow {
    pub fn of(window: &Window) -> Self {
        Self(win32::handle(window))
    }

    fn run(self, cx: &mut App, change: impl FnOnce(isize) + 'static) {
        self.run_after(Duration::ZERO, cx, change);
    }

    fn run_after(self, delay: Duration, cx: &mut App, change: impl FnOnce(isize) + 'static) {
        let Some(hwnd) = self.0 else { return };
        cx.spawn(async move |cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            if win32::exists(hwnd) {
                change(hwnd);
            }
        })
        .detach();
    }

    /// Moves and sizes the whole window, frame included, in screen pixels
    /// (`MoveAndResize`).
    pub fn set_bounds(self, x: i32, y: i32, size: Size<DevicePixels>, cx: &mut App) {
        self.run(cx, move |hwnd| win32::set_bounds(hwnd, x, y, size.width.0, size.height.0));
    }

    /// Keeps the window above all others.
    pub fn set_always_on_top(self, on: bool, cx: &mut App) {
        self.run(cx, move |hwnd| win32::set_topmost(hwnd, on));
    }

    /// Takes the window off the screen and the taskbar; it stays alive.
    pub fn hide(self, cx: &mut App) {
        self.run(cx, win32::hide);
    }

    /// Hides the window, then shows and activates it again.
    pub fn hide_for(self, delay: Duration, cx: &mut App) {
        self.hide(cx);
        self.run_after(delay, cx, win32::show);
    }

    /// Back from maximized or minimized.
    pub fn restore(self, cx: &mut App) {
        self.run(cx, win32::restore);
    }

    /// Restores a window after `delay`, e.g. after `Window::minimize_window`.
    pub fn restore_after(self, delay: Duration, cx: &mut App) {
        self.run_after(delay, cx, win32::restore);
    }

    /// Holds resizing within `limits` from now on.
    pub fn set_size_limits(self, limits: SizeLimits, cx: &mut App) {
        self.run(cx, move |hwnd| win32::set_limits(hwnd, limits));
    }
}

/// `TitleBarHeightOption`, for a title bar over the content.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TitleBarHeightOption {
    #[default]
    Standard,
    Tall,
    Collapsed,
}

impl TitleBarHeightOption {
    pub fn height(self) -> gpui_kit::Pixels {
        px(match self {
            Self::Standard => 32.,
            Self::Tall => 48.,
            Self::Collapsed => 0.,
        })
    }
}

/// `TitleBarTheme`: which theme the title bar takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TitleBarTheme {
    /// The light bar of windows that predate dark mode.
    #[default]
    Legacy,
    /// The system's app theme.
    UseDefaultAppMode,
    Light,
    Dark,
}

impl TitleBarTheme {
    pub fn variant(self, system: WindowAppearance) -> ThemeVariant {
        match self {
            Self::Legacy | Self::Light => ThemeVariant::Light,
            Self::UseDefaultAppMode => ThemeVariant::from_appearance(system),
            Self::Dark => ThemeVariant::Dark,
        }
    }
}

/// `AppWindowTitleBar`'s colours; None keeps the theme's.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AppWindowTitleBarColors {
    pub background: Option<Hsla>,
    pub foreground: Option<Hsla>,
    pub inactive_background: Option<Hsla>,
    pub inactive_foreground: Option<Hsla>,
    pub button_background: Option<Hsla>,
    pub button_foreground: Option<Hsla>,
    pub button_hover_background: Option<Hsla>,
    pub button_hover_foreground: Option<Hsla>,
    pub button_pressed_background: Option<Hsla>,
    pub button_pressed_foreground: Option<Hsla>,
    pub button_inactive_background: Option<Hsla>,
    pub button_inactive_foreground: Option<Hsla>,
}

/// A title bar drawn with `AppWindowTitleBar`'s settings, for a window opened
/// with [`crate::titlebar_options`]. With the content extended into it, put it
/// over the top of the content; it then shows only the caption buttons.
#[derive(IntoElement)]
pub struct AppWindowTitleBar {
    title: SharedString,
    colors: AppWindowTitleBarColors,
    height: TitleBarHeightOption,
    extends_content: bool,
    theme: Option<TitleBarTheme>,
}

impl AppWindowTitleBar {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            colors: AppWindowTitleBarColors::default(),
            height: TitleBarHeightOption::Standard,
            extends_content: false,
            theme: None,
        }
    }

    pub fn colors(mut self, colors: AppWindowTitleBarColors) -> Self {
        self.colors = colors;
        self
    }

    /// `PreferredHeightOption`; as in WinUI it counts only over extended content.
    pub fn height_option(mut self, height: TitleBarHeightOption) -> Self {
        self.height = height;
        self
    }

    /// `ExtendsContentIntoTitleBar`.
    pub fn extends_content(mut self, extends: bool) -> Self {
        self.extends_content = extends;
        self
    }

    /// `PreferredTheme`; unset, the bar has the theme around it.
    pub fn preferred_theme(mut self, theme: TitleBarTheme) -> Self {
        self.theme = Some(theme);
        self
    }
}

impl RenderOnce for AppWindowTitleBar {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let variant = self.theme.map(|theme| theme.variant(window.appearance()));
        crate::RequestedTheme::new(variant, Bar(self))
    }
}

#[derive(IntoElement)]
struct Bar(AppWindowTitleBar);

impl RenderOnce for Bar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let AppWindowTitleBar { title, colors, height, extends_content, theme: preferred } = self.0;
        let height = if extends_content { height } else { TitleBarHeightOption::Standard };
        if height == TitleBarHeightOption::Collapsed {
            return div().into_any_element();
        }
        let active = window.is_window_active();
        let theme = cx.winui();
        // a preferred theme paints its own bar; otherwise Mica shows through
        let base = preferred.map(|_| theme.color(keys::SOLID_BACKGROUND_FILL_COLOR_BASE));
        let (background, foreground) = if active {
            (colors.background.or(base), colors.foreground.unwrap_or_else(|| theme.color(keys::TEXT_FILL_COLOR_PRIMARY)))
        } else {
            (
                colors.inactive_background.or(base),
                colors.inactive_foreground.unwrap_or_else(|| theme.color(keys::TEXT_FILL_COLOR_TERTIARY)),
            )
        };
        let buttons = [
            ("winui-app-window-min", "\u{e921}", WindowControlArea::Min),
            if window.is_maximized() {
                ("winui-app-window-max", "\u{e923}", WindowControlArea::Max)
            } else {
                ("winui-app-window-max", "\u{e922}", WindowControlArea::Max)
            },
            ("winui-app-window-close", "\u{e8bb}", WindowControlArea::Close),
        ]
        .map(|(id, glyph, area)| caption_button(id, glyph, area, &colors, window, cx));
        div()
            .id("winui-app-window-title-bar")
            .window_control_area(WindowControlArea::Drag)
            .flex()
            .flex_none()
            .items_center()
            .w_full()
            .h(height.height())
            .when_some(background.filter(|_| !extends_content), |d, bg| d.bg(bg))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pl(px(16.))
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(foreground)
                    .whitespace_nowrap()
                    .when(!extends_content, |d| d.child(title)),
            )
            .children(buttons)
            .into_any_element()
    }
}

fn caption_button(
    id: &'static str,
    glyph: &'static str,
    area: WindowControlArea,
    colors: &AppWindowTitleBarColors,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let el_id = ElementId::Name(id.into());
    let visual = VisualState::of(&el_id, window, cx);
    let common = visual.read(cx).common(false);
    let active = window.is_window_active();
    let theme = cx.winui();
    let clear = hsla(0., 0., 0., 0.);
    let text = theme.color(keys::TEXT_FILL_COLOR_PRIMARY);
    let (bg, fg) = match common {
        // the close button stays red whatever the hover colours say
        CommonState::PointerOver if area == WindowControlArea::Close => (rgb(0xc42b1c).into(), rgb(0xffffff).into()),
        CommonState::Pressed if area == WindowControlArea::Close => (hsla(5. / 360., 0.75, 0.43, 0.9), hsla(0., 0., 1., 0.7)),
        CommonState::PointerOver => (
            colors.button_hover_background.unwrap_or_else(|| theme.color(keys::SUBTLE_FILL_COLOR_SECONDARY)),
            colors.button_hover_foreground.unwrap_or(text),
        ),
        CommonState::Pressed => (
            colors.button_pressed_background.unwrap_or_else(|| theme.color(keys::SUBTLE_FILL_COLOR_TERTIARY)),
            colors.button_pressed_foreground.unwrap_or_else(|| theme.color(keys::TEXT_FILL_COLOR_SECONDARY)),
        ),
        _ if !active => (
            colors.button_inactive_background.unwrap_or(clear),
            colors.button_inactive_foreground.unwrap_or_else(|| theme.color(keys::TEXT_FILL_COLOR_TERTIARY)),
        ),
        _ => (colors.button_background.unwrap_or(clear), colors.button_foreground.unwrap_or(text)),
    };
    let symbol = theme.symbol_font();
    track_pointer(
        div()
            .id(el_id)
            .occlude()
            .window_control_area(area)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(46.))
            .h_full()
            .bg(bg)
            .font_family(symbol)
            .text_size(px(10.))
            .line_height(px(10.))
            .text_color(fg)
            .child(glyph),
        &visual,
    )
    .into_any_element()
}

#[cfg(windows)]
mod win32 {
    use std::cell::RefCell;
    use std::collections::HashMap;

    use gpui_kit::Window;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DwmSetWindowAttribute};
    use windows::core::{BOOL, link};

    use super::SizeLimits;

    // declared here: they live behind the windows crate's Win32_UI_WindowsAndMessaging,
    // which the library doesn't turn on
    link!("user32.dll" "system" fn SetWindowPos(hwnd: HWND, after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> BOOL);
    link!("user32.dll" "system" fn ShowWindow(hwnd: HWND, command: i32) -> BOOL);
    link!("user32.dll" "system" fn SetForegroundWindow(hwnd: HWND) -> BOOL);
    link!("user32.dll" "system" fn IsWindow(hwnd: HWND) -> BOOL);
    link!("user32.dll" "system" fn GetWindowRect(hwnd: HWND, rect: *mut RECT) -> BOOL);
    link!("user32.dll" "system" fn GetClientRect(hwnd: HWND, rect: *mut RECT) -> BOOL);
    link!("user32.dll" "system" fn CallWindowProcW(previous: isize, hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT);
    #[cfg(target_pointer_width = "64")]
    link!("user32.dll" "system" fn GetWindowLongPtrW(hwnd: HWND, index: i32) -> isize);
    #[cfg(target_pointer_width = "64")]
    link!("user32.dll" "system" fn SetWindowLongPtrW(hwnd: HWND, index: i32, value: isize) -> isize);
    #[cfg(target_pointer_width = "32")]
    link!("user32.dll" "system" fn GetWindowLongW(hwnd: HWND, index: i32) -> isize);
    #[cfg(target_pointer_width = "32")]
    link!("user32.dll" "system" fn SetWindowLongW(hwnd: HWND, index: i32, value: isize) -> isize);
    #[cfg(target_pointer_width = "32")]
    use {GetWindowLongW as GetWindowLongPtrW, SetWindowLongW as SetWindowLongPtrW};

    const GWL_STYLE: i32 = -16;
    const GWLP_WNDPROC: i32 = -4;
    const SWP_NOSIZE: u32 = 0x1;
    const SWP_NOMOVE: u32 = 0x2;
    const SWP_NOZORDER: u32 = 0x4;
    const SWP_NOACTIVATE: u32 = 0x10;
    const SWP_FRAMECHANGED: u32 = 0x20;
    const HWND_TOPMOST: isize = -1;
    const HWND_NOTOPMOST: isize = -2;
    const SW_HIDE: i32 = 0;
    const SW_SHOW: i32 = 5;
    const SW_RESTORE: i32 = 9;
    const WM_GETMINMAXINFO: u32 = 0x24;
    const WM_NCDESTROY: u32 = 0x82;
    const DWMWA_COLOR_DEFAULT: u32 = 0xffff_ffff;
    const DWMWA_COLOR_NONE: u32 = 0xffff_fffe;

    #[repr(C)]
    struct MinMaxInfo {
        reserved: POINT,
        max_size: POINT,
        max_position: POINT,
        min_track: POINT,
        max_track: POINT,
    }

    /// The window procedure a limited window had, and its limits.
    #[derive(Clone, Copy)]
    struct Hook {
        previous: isize,
        limits: SizeLimits,
    }

    thread_local! {
        static HOOKS: RefCell<HashMap<isize, Hook>> = RefCell::default();
    }

    fn window(hwnd: isize) -> HWND {
        HWND(hwnd as *mut _)
    }

    pub(super) fn handle(window: &Window) -> Option<isize> {
        let handle = HasWindowHandle::window_handle(window).ok()?;
        match handle.as_raw() {
            RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
            _ => None,
        }
    }

    pub(super) fn exists(hwnd: isize) -> bool {
        // SAFETY: IsWindow takes any value
        unsafe { IsWindow(window(hwnd)).as_bool() }
    }

    // SAFETY for the calls below: `hwnd` is a window of this thread, checked alive by the caller

    pub(super) fn set_style(hwnd: isize, style: impl FnOnce(u32) -> u32) {
        unsafe {
            let next = style(GetWindowLongPtrW(window(hwnd), GWL_STYLE) as u32);
            SetWindowLongPtrW(window(hwnd), GWL_STYLE, next as isize);
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED;
            let _ = SetWindowPos(window(hwnd), 0, 0, 0, 0, 0, flags);
        }
    }

    pub(super) fn set_border(hwnd: isize, on: bool) {
        let color = if on { DWMWA_COLOR_DEFAULT } else { DWMWA_COLOR_NONE };
        // Windows 10 has no such attribute and says so, which is fine
        unsafe {
            let _ = DwmSetWindowAttribute(window(hwnd), DWMWA_BORDER_COLOR, &color as *const u32 as *const _, 4);
        }
    }

    pub(super) fn set_topmost(hwnd: isize, on: bool) {
        let after = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
        unsafe {
            let _ = SetWindowPos(window(hwnd), after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }

    pub(super) fn set_bounds(hwnd: isize, x: i32, y: i32, width: i32, height: i32) {
        unsafe {
            let _ = SetWindowPos(window(hwnd), 0, x, y, width, height, SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }

    pub(super) fn hide(hwnd: isize) {
        unsafe {
            let _ = ShowWindow(window(hwnd), SW_HIDE);
        }
    }

    pub(super) fn show(hwnd: isize) {
        unsafe {
            let _ = ShowWindow(window(hwnd), SW_SHOW);
            let _ = SetForegroundWindow(window(hwnd));
        }
    }

    pub(super) fn restore(hwnd: isize) {
        unsafe {
            let _ = ShowWindow(window(hwnd), SW_RESTORE);
        }
    }

    pub(super) fn set_limits(hwnd: isize, limits: SizeLimits) {
        let hooked = HOOKS.with_borrow_mut(|hooks| hooks.get_mut(&hwnd).map(|hook| hook.limits = limits).is_some());
        if hooked {
            return;
        }
        // SAFETY: the new procedure forwards every message to the one it replaces
        unsafe {
            let previous = GetWindowLongPtrW(window(hwnd), GWLP_WNDPROC);
            HOOKS.with_borrow_mut(|hooks| hooks.insert(hwnd, Hook { previous, limits }));
            SetWindowLongPtrW(window(hwnd), GWLP_WNDPROC, limited as *const () as isize);
        }
    }

    unsafe extern "system" fn limited(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        let key = hwnd.0 as isize;
        let Some(hook) = HOOKS.with_borrow(|hooks| hooks.get(&key).copied()) else { return LRESULT(0) };
        // SAFETY: `previous` is the procedure this one replaced on this window
        let result = unsafe { CallWindowProcW(hook.previous, hwnd, message, w, l) };
        if message == WM_GETMINMAXINFO {
            // SAFETY: the message carries a MINMAXINFO
            let info = unsafe { &mut *(l.0 as *mut MinMaxInfo) };
            let (mut outer, mut client) = (RECT::default(), RECT::default());
            if hook.limits.client {
                // SAFETY: both rectangles are ours
                unsafe {
                    let _ = GetWindowRect(hwnd, &mut outer);
                    let _ = GetClientRect(hwnd, &mut client);
                }
            }
            let frame = POINT { x: outer.right - outer.left - client.right, y: outer.bottom - outer.top - client.bottom };
            if let Some(min) = hook.limits.min {
                info.min_track = POINT { x: min.width.0 + frame.x, y: min.height.0 + frame.y };
            }
            if let Some(max) = hook.limits.max {
                info.max_track = POINT { x: max.width.0 + frame.x, y: max.height.0 + frame.y };
            }
        } else if message == WM_NCDESTROY {
            HOOKS.with_borrow_mut(|hooks| hooks.remove(&key));
        }
        result
    }
}

#[cfg(not(windows))]
mod win32 {
    use gpui_kit::Window;

    use super::SizeLimits;

    pub(super) fn handle(_: &Window) -> Option<isize> {
        None
    }

    pub(super) fn exists(_: isize) -> bool {
        false
    }

    pub(super) fn set_style(_: isize, _: impl FnOnce(u32) -> u32) {}
    pub(super) fn set_border(_: isize, _: bool) {}
    pub(super) fn set_topmost(_: isize, _: bool) {}
    pub(super) fn set_bounds(_: isize, _: i32, _: i32, _: i32, _: i32) {}
    pub(super) fn hide(_: isize) {}
    pub(super) fn show(_: isize) {}
    pub(super) fn restore(_: isize) {}
    pub(super) fn set_limits(_: isize, _: SizeLimits) {}
}

#[cfg(test)]
mod tests {
    use gpui_kit::size;

    use super::*;

    #[test]
    fn a_title_bar_needs_a_border() {
        let mut presenter = OverlappedPresenter::default();
        presenter.set_border(false);
        assert!(!presenter.has_title_bar() && !presenter.has_border());
        presenter.set_title_bar(true);
        assert!(presenter.has_border());
    }

    #[test]
    fn presenter_styles() {
        let mut presenter = OverlappedPresenter::default();
        let all = presenter.style(0);
        assert_eq!(all, WS_CAPTION | WS_THICKFRAME | WS_MAXIMIZEBOX | WS_MINIMIZEBOX);
        presenter.is_resizable = false;
        presenter.set_border(false);
        assert_eq!(presenter.style(all), WS_POPUP | WS_MAXIMIZEBOX | WS_MINIMIZEBOX);
    }

    #[test]
    fn compact_overlay_covers_its_share() {
        let work = size(px(1000.), px(800.));
        assert_eq!(CompactOverlaySize::Large.size_in(work), size(px(500.), px(400.)));
        let small = CompactOverlaySize::Small.size_in(work);
        let share = small.width.as_f32() * small.height.as_f32() / 800_000.;
        assert!((share - 0.05).abs() < 0.001);
    }
}
