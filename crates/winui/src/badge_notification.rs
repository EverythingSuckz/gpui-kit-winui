//! WinUI's BadgeNotificationManager: a number or a sign on the app's taskbar button.
use std::io;

use gpui_kit::{App, Task, Window};
use image::RgbaImage;

use crate::tokens::{ThemeVariant, WinUiTheme, keys};
use crate::zoom_text::mask;

/// `BadgeNotificationGlyph`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BadgeNotificationGlyph {
    #[default]
    None,
    Activity,
    Alarm,
    Alert,
    Attention,
    Available,
    Away,
    Busy,
    Error,
    NewMessage,
    Paused,
    Playing,
    Unavailable,
}

impl BadgeNotificationGlyph {
    pub const ALL: [Self; 13] = [
        Self::None,
        Self::Activity,
        Self::Alarm,
        Self::Alert,
        Self::Attention,
        Self::Available,
        Self::Away,
        Self::Busy,
        Self::Error,
        Self::NewMessage,
        Self::Paused,
        Self::Playing,
        Self::Unavailable,
    ];
}

/// `BadgeNotificationManager`. It needs no package, unlike WinUI's: the badge is
/// the overlay icon of the window's taskbar button, and goes when the window
/// closes. In the browser it sits on the tab's icon, and on the app's own icon
/// once the page is installed as an app.
pub struct BadgeNotificationManager;

impl BadgeNotificationManager {
    /// `SetBadgeAsCount`: above 99 it says 99+, and 0 clears it.
    pub fn set_badge_as_count(count: u32, window: &Window, cx: &mut App) -> Task<io::Result<()>> {
        system::set((count > 0).then_some(Badge::Count(count)), window, cx)
    }

    /// `SetBadgeAsGlyph`: `None` clears it.
    pub fn set_badge_as_glyph(glyph: BadgeNotificationGlyph, window: &Window, cx: &mut App) -> Task<io::Result<()>> {
        system::set((glyph != BadgeNotificationGlyph::None).then_some(Badge::Glyph(glyph)), window, cx)
    }

    pub fn clear_badge(window: &Window, cx: &mut App) -> Task<io::Result<()>> {
        system::set(None, window, cx)
    }
}

#[derive(Clone, Copy)]
#[cfg_attr(not(any(windows, target_family = "wasm")), allow(dead_code))]
enum Badge {
    Count(u32),
    Glyph(BadgeNotificationGlyph),
}

type Rgb = [u8; 3];

#[cfg_attr(not(any(windows, target_family = "wasm")), allow(dead_code))]
impl Badge {
    /// What Windows writes on its badges, and the font size next to the badge's.
    fn text(self) -> (String, f32) {
        match self {
            Self::Count(100..) => ("99+".into(), 0.45),
            Self::Count(count) => (count.to_string(), 0.7),
            Self::Glyph(glyph) => {
                use BadgeNotificationGlyph::*;
                let glyph = match glyph {
                    Activity => "\u{edab}",
                    Alarm => "\u{edac}",
                    Alert => "\u{edad}",
                    Attention => "\u{edb1}",
                    Error => "\u{edae}",
                    NewMessage => "\u{edb3}",
                    Paused => "\u{edb4}",
                    Playing => "\u{edb5}",
                    None | Available | Away | Busy | Unavailable => "",
                };
                (glyph.into(), 0.75)
            }
        }
    }

    /// The badge and what is on it.
    fn colors(self, theme: &WinUiTheme) -> (Rgb, Rgb) {
        use BadgeNotificationGlyph::*;
        const WHITE: Rgb = [255; 3];
        match self {
            Self::Glyph(Alert | Attention | Error) => ([215, 59, 2], WHITE),
            Self::Glyph(Available) => ([0, 129, 23], WHITE),
            Self::Glyph(Away) => ([255, 194, 10], WHITE),
            Self::Glyph(Busy) => ([216, 33, 40], WHITE),
            Self::Glyph(Unavailable) => ([153; 3], WHITE),
            _ => {
                let color = |key| {
                    let color = theme.color(key).to_rgb();
                    [color.r, color.g, color.b].map(|c| (c * 255.).round() as u8)
                };
                (color(keys::ACCENT_FILL_COLOR_DEFAULT_BRUSH), color(keys::TEXT_ON_ACCENT_FILL_COLOR_PRIMARY_BRUSH))
            }
        }
    }

    /// None if its sign can't be drawn.
    fn draw(self, size: u32, theme: &WinUiTheme) -> Option<RgbaImage> {
        // drawn this many times larger, then averaged
        const FINE: u32 = 8;
        let (text, font_size) = self.text();
        let family = if matches!(self, Self::Count(_)) { theme.font_family.clone() } else { theme.symbol_font() };
        let wide = size * FINE;
        let ink = if text.is_empty() { None } else { Some(mask(&text, family, 400, wide as f32 * font_size)?) };
        let covered = |x: u32, y: u32| {
            let Some(ink) = &ink else { return 0 };
            let (x, y) = (x as i32 - (wide as i32 - ink.width as i32) / 2, y as i32 - (wide as i32 - ink.height as i32) / 2);
            let inside = x >= 0 && y >= 0 && (x as usize) < ink.width && (y as usize) < ink.height;
            if inside { ink.pixels[y as usize * ink.width + x as usize] as u32 } else { 0 }
        };
        let (fill, on) = self.colors(theme);
        let radius = wide as f32 / 2.;
        Some(RgbaImage::from_fn(size, size, |x, y| {
            let (mut disc, mut glyph) = (0, 0);
            for (x, y) in (0..FINE * FINE).map(|i| (x * FINE + i % FINE, y * FINE + i / FINE)) {
                if (x as f32 + 0.5 - radius).hypot(y as f32 + 0.5 - radius) <= radius {
                    disc += 1;
                    glyph += covered(x, y);
                }
            }
            let share = glyph as f32 / (disc.max(1) * 255) as f32;
            let [r, g, b] = [0, 1, 2].map(|i| (fill[i] as f32 + (on[i] as f32 - fill[i] as f32) * share).round() as u8);
            image::Rgba([r, g, b, (disc * 255 / (FINE * FINE)) as u8])
        }))
    }
}

#[cfg(any(windows, target_family = "wasm"))]
fn unsigned() -> io::Error {
    io::Error::other("the badge's sign couldn't be drawn")
}

#[cfg(windows)]
mod system {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
    use windows::Win32::UI::Shell::{ITaskbarList3, TaskbarList};
    use windows::Win32::UI::WindowsAndMessaging::{CreateIconFromResourceEx, DestroyIcon, HICON, LR_DEFAULTCOLOR, SM_CXSMICON};
    use windows::core::{HSTRING, w};

    use super::*;

    /// The taskbar follows Windows' own mode, which can differ from the apps'.
    fn taskbar() -> ThemeVariant {
        let (mut light, mut size) = (0u32, 4u32);
        // SAFETY: the value goes into a live local of the size it is told
        let read = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
                w!("SystemUsesLightTheme"),
                RRF_RT_REG_DWORD,
                None,
                Some(&mut light as *mut u32 as *mut _),
                Some(&mut size),
            )
        };
        if read.is_ok() && light == 1 { ThemeVariant::Light } else { ThemeVariant::Dark }
    }

    fn icon(picture: &RgbaImage) -> io::Result<HICON> {
        let mut png = io::Cursor::new(Vec::new());
        picture.write_to(&mut png, image::ImageFormat::Png).map_err(io::Error::other)?;
        let side = picture.width() as i32;
        // SAFETY: an icon's bits may be a PNG, and the call copies them
        Ok(unsafe { CreateIconFromResourceEx(png.get_ref(), true, 0x0003_0000, side, side, LR_DEFAULTCOLOR) }?)
    }

    pub(super) fn set(badge: Option<Badge>, window: &Window, cx: &mut App) -> Task<io::Result<()>> {
        let window = crate::backdrop::hwnd(window).map(|window| window.0 as isize);
        // the taskbar is another process: waiting for it lets window messages in,
        // which can't be handled while the app is in use
        cx.foreground_executor().spawn(async move {
            let window = HWND(window.ok_or(io::ErrorKind::Unsupported)? as *mut _);
            // SAFETY: plain calls; the taskbar copies the icon, so it is ours to free
            unsafe {
                let taskbar_list: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)?;
                taskbar_list.HrInit()?;
                let Some(badge) = badge else {
                    return Ok(taskbar_list.SetOverlayIcon(window, HICON::default(), None)?);
                };
                let size = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForWindow(window)).max(16) as u32;
                let picture = badge.draw(size, &WinUiTheme::new(taskbar())).ok_or_else(unsigned)?;
                let icon = icon(&picture)?;
                let name = match badge {
                    Badge::Count(count) => count.to_string(),
                    Badge::Glyph(glyph) => format!("{glyph:?}"),
                };
                let result = taskbar_list.SetOverlayIcon(window, icon, &HSTRING::from(name));
                DestroyIcon(icon).ok();
                Ok(result?)
            }
        })
    }
}

#[cfg(target_family = "wasm")]
mod system {
    use std::cell::RefCell;

    use js_sys::{Function, Reflect};
    use wasm_bindgen::{Clamped, JsCast as _, JsValue};
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{CanvasRenderingContext2d, Document, HtmlCanvasElement, HtmlImageElement, HtmlLinkElement, ImageData};

    use super::*;

    thread_local! {
        /// The tab's icon without a badge.
        static PLAIN: RefCell<Option<String>> = const { RefCell::new(None) };
        static LATEST: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    fn error(value: JsValue) -> io::Error {
        io::Error::other(format!("{value:?}"))
    }

    /// Does nothing until the page is installed as an app.
    fn app_icon(badge: Option<Badge>) {
        let Some(navigator) = web_sys::window().map(|window| window.navigator()) else { return };
        let (name, count) = match badge {
            Some(Badge::Count(count)) => ("setAppBadge", Some(count)),
            Some(_) => ("setAppBadge", None),
            None => ("clearAppBadge", None),
        };
        let Some(call) = Reflect::get(&navigator, &name.into()).ok().and_then(|call| call.dyn_into::<Function>().ok()) else { return };
        let result = count.map_or_else(|| call.call0(&navigator), |count| call.call1(&navigator, &count.into()));
        if let Some(promise) = result.ok().and_then(|result| result.dyn_into::<js_sys::Promise>().ok()) {
            wasm_bindgen_futures::spawn_local(async move {
                JsFuture::from(promise).await.ok();
            });
        }
    }

    fn canvas(document: &Document, size: u32) -> io::Result<(HtmlCanvasElement, CanvasRenderingContext2d)> {
        let canvas: HtmlCanvasElement = document.create_element("canvas").map_err(error)?.unchecked_into();
        canvas.set_width(size);
        canvas.set_height(size);
        let context = canvas.get_context("2d").map_err(error)?.ok_or(io::ErrorKind::Unsupported)?.unchecked_into();
        Ok((canvas, context))
    }

    pub(super) fn set(badge: Option<Badge>, _: &Window, cx: &mut App) -> Task<io::Result<()>> {
        app_icon(badge);
        const SIZE: u32 = 64;
        const GAP: f64 = 4.;
        let theme = WinUiTheme::new(ThemeVariant::from_appearance(cx.window_appearance()));
        let mark = match badge.map(|badge| badge.draw(SIZE * 5 / 8, &theme).ok_or_else(unsigned)).transpose() {
            Ok(mark) => mark,
            Err(error) => return Task::ready(Err(error)),
        };
        let turn = LATEST.get() + 1;
        LATEST.set(turn);
        cx.foreground_executor().spawn(async move {
            let document = web_sys::window().and_then(|window| window.document()).ok_or(io::ErrorKind::Unsupported)?;
            let link = document.query_selector("link[rel~=icon]").map_err(error)?.ok_or(io::ErrorKind::NotFound)?;
            let link: HtmlLinkElement = link.unchecked_into();
            let plain = PLAIN.with_borrow_mut(|plain| plain.get_or_insert_with(|| link.href()).clone());
            let Some(mark) = mark else {
                link.set_href(&plain);
                return Ok(());
            };
            let icon = HtmlImageElement::new().map_err(error)?;
            icon.set_src(&plain);
            JsFuture::from(icon.decode()).await.map_err(error)?;
            // a later badge may have overtaken this one
            if LATEST.get() != turn {
                return Ok(());
            }
            let (whole, context) = canvas(&document, SIZE)?;
            context.draw_image_with_html_image_element_and_dw_and_dh(&icon, 0., 0., SIZE as f64, SIZE as f64).map_err(error)?;
            let (corner, inner) = canvas(&document, mark.width())?;
            let pixels = ImageData::new_with_u8_clamped_array(Clamped(mark.as_raw()), mark.width()).map_err(error)?;
            inner.put_image_data(&pixels, 0., 0.).map_err(error)?;
            let at = (SIZE - mark.width()) as f64;
            // a gap round the badge, or it melts into an icon of its colour
            let radius = mark.width() as f64 / 2.;
            context.set_global_composite_operation("destination-out").map_err(error)?;
            context.arc(at + radius, at + radius, radius + GAP, 0., std::f64::consts::TAU).map_err(error)?;
            context.fill();
            context.set_global_composite_operation("source-over").map_err(error)?;
            context.draw_image_with_html_canvas_element(&corner, at, at).map_err(error)?;
            link.set_href(&whole.to_data_url().map_err(error)?);
            Ok(())
        })
    }
}

#[cfg(not(any(windows, target_family = "wasm")))]
mod system {
    use super::*;

    pub(super) fn set(_: Option<Badge>, _: &Window, _: &mut App) -> Task<io::Result<()>> {
        Task::ready(Err(io::ErrorKind::Unsupported.into()))
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn every_badge_is_a_disc_with_its_sign() {
        let theme = WinUiTheme::new(ThemeVariant::Dark);
        for glyph in BadgeNotificationGlyph::ALL.into_iter().skip(1) {
            let badge = Badge::Glyph(glyph);
            let picture = badge.draw(20, &theme).unwrap_or_else(|| panic!("no sign for {glyph:?}"));
            let (fill, _) = badge.colors(&theme);
            assert_eq!(picture.get_pixel(0, 0).0[3], 0);
            assert_eq!(picture.get_pixel(10, 1).0[..3], fill, "{glyph:?}");
            let signed = picture.pixels().any(|p| p.0[3] == 255 && p.0[..3] != fill);
            assert_eq!(signed, !badge.text().0.is_empty(), "{glyph:?}");
        }
    }
}
