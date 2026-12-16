use super::{AccentShade, SystemColor};

/// The seven accent shades WinUI reads from Windows. Values are `0xRRGGBB`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccentPalette {
    pub base: u32,
    pub light1: u32,
    pub light2: u32,
    pub light3: u32,
    pub dark1: u32,
    pub dark2: u32,
    pub dark3: u32,
}

impl AccentPalette {
    /// Windows 11's default blue, used where the system accent can't be read.
    pub const WINDOWS_DEFAULT: Self = Self {
        base: 0x0067c0,
        light1: 0x4cc2ff,
        light2: 0x60cdff,
        light3: 0x99ebff,
        dark1: 0x005fb8,
        dark2: 0x003e92,
        dark3: 0x001a68,
    };

    /// The user's accent on Windows, otherwise [`Self::WINDOWS_DEFAULT`].
    pub fn system() -> Self {
        #[cfg(windows)]
        if let Some(palette) = windows_accent() {
            return palette;
        }
        Self::WINDOWS_DEFAULT
    }

    /// A palette derived from one colour, for apps with their own brand accent.
    /// Lighter shades mix toward white, darker toward black.
    pub fn from_base(base: u32) -> Self {
        let mix = |toward: u32, amount: f32| {
            let channel = |shift: u32| {
                let from = ((base >> shift) & 0xff) as f32;
                let to = ((toward >> shift) & 0xff) as f32;
                ((from + (to - from) * amount).round() as u32) << shift
            };
            channel(16) | channel(8) | channel(0)
        };
        Self {
            base,
            light1: mix(0xffffff, 0.3),
            light2: mix(0xffffff, 0.5),
            light3: mix(0xffffff, 0.7),
            dark1: mix(0x000000, 0.1),
            dark2: mix(0x000000, 0.35),
            dark3: mix(0x000000, 0.6),
        }
    }

    pub fn shade(&self, shade: AccentShade) -> u32 {
        match shade {
            AccentShade::Base => self.base,
            AccentShade::Light1 => self.light1,
            AccentShade::Light2 => self.light2,
            AccentShade::Light3 => self.light3,
            AccentShade::Dark1 => self.dark1,
            AccentShade::Dark2 => self.dark2,
            AccentShade::Dark3 => self.dark3,
        }
    }
}

/// Colours for the high-contrast theme. Values are `0xRRGGBB`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemColors {
    pub button_face: u32,
    pub button_text: u32,
    pub gray_text: u32,
    pub highlight: u32,
    pub highlight_text: u32,
    pub hotlight: u32,
    pub window: u32,
    pub window_text: u32,
}

impl SystemColors {
    /// Windows' classic "High Contrast Black", used where system colours can't be read.
    pub const HIGH_CONTRAST_BLACK: Self = Self {
        button_face: 0x000000,
        button_text: 0xffffff,
        gray_text: 0x3ff23f,
        highlight: 0x1aebff,
        highlight_text: 0x000000,
        hotlight: 0xffff00,
        window: 0x000000,
        window_text: 0xffffff,
    };

    pub fn system() -> Self {
        #[cfg(windows)]
        return windows_system_colors();
        #[cfg(not(windows))]
        Self::HIGH_CONTRAST_BLACK
    }

    pub fn get(&self, color: SystemColor) -> u32 {
        match color {
            SystemColor::ButtonFace => self.button_face,
            SystemColor::ButtonText => self.button_text,
            SystemColor::GrayText => self.gray_text,
            SystemColor::Highlight => self.highlight,
            SystemColor::HighlightText => self.highlight_text,
            SystemColor::Hotlight => self.hotlight,
            SystemColor::Window => self.window,
            SystemColor::WindowText => self.window_text,
        }
    }
}

/// WinUI's `ContentControlThemeFontFamily` resolves to Segoe UI Variable on Windows 11.
pub(crate) fn font_family() -> &'static str {
    #[cfg(windows)]
    return "Segoe UI Variable Text";
    #[cfg(target_family = "wasm")]
    return crate::web::TEXT_FAMILY;
    #[cfg(not(any(windows, target_family = "wasm")))]
    ".SystemUIFont"
}

#[cfg(windows)]
fn windows_accent() -> Option<AccentPalette> {
    use windows::UI::ViewManagement::{UIColorType, UISettings};
    let settings = UISettings::new().ok()?;
    let get = |kind: UIColorType| -> Option<u32> {
        let c = settings.GetColorValue(kind).ok()?;
        Some((c.R as u32) << 16 | (c.G as u32) << 8 | c.B as u32)
    };
    Some(AccentPalette {
        base: get(UIColorType::Accent)?,
        light1: get(UIColorType::AccentLight1)?,
        light2: get(UIColorType::AccentLight2)?,
        light3: get(UIColorType::AccentLight3)?,
        dark1: get(UIColorType::AccentDark1)?,
        dark2: get(UIColorType::AccentDark2)?,
        dark3: get(UIColorType::AccentDark3)?,
    })
}

#[cfg(windows)]
fn windows_system_colors() -> SystemColors {
    use windows::Win32::Graphics::Gdi::{
        COLOR_BTNFACE, COLOR_BTNTEXT, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_HOTLIGHT,
        COLOR_WINDOW, COLOR_WINDOWTEXT, GetSysColor, SYS_COLOR_INDEX,
    };
    // COLORREF is 0x00BBGGRR
    let get = |index: SYS_COLOR_INDEX| {
        let bgr = unsafe { GetSysColor(index) };
        (bgr & 0xff) << 16 | (bgr & 0xff00) | (bgr >> 16) & 0xff
    };
    SystemColors {
        button_face: get(COLOR_BTNFACE),
        button_text: get(COLOR_BTNTEXT),
        gray_text: get(COLOR_GRAYTEXT),
        highlight: get(COLOR_HIGHLIGHT),
        highlight_text: get(COLOR_HIGHLIGHTTEXT),
        hotlight: get(COLOR_HOTLIGHT),
        window: get(COLOR_WINDOW),
        window_text: get(COLOR_WINDOWTEXT),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_derived_palette_keeps_its_base_and_orders_its_shades() {
        let p = AccentPalette::from_base(0x0067c0);
        let luma = |c: u32| ((c >> 16) & 0xff) + ((c >> 8) & 0xff) + (c & 0xff);
        assert_eq!(p.base, 0x0067c0);
        assert!(luma(p.light3) > luma(p.light2) && luma(p.light2) > luma(p.light1) && luma(p.light1) > luma(p.base));
        assert!(luma(p.base) > luma(p.dark1) && luma(p.dark1) > luma(p.dark2) && luma(p.dark2) > luma(p.dark3));
    }
}
