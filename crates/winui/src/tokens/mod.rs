//! WinUI 3 theme resources, generated from microsoft-ui-xaml, plus the parts that
//! only exist at run time: the system accent colour and high-contrast colours.

mod generated;
mod system;

use crate::ThemeResources;
pub use generated::keys;
pub use system::{AccentPalette, SystemColors};

use gpui_kit::{App, Global, Hsla, Pixels, Rgba, SharedString, WindowAppearance, px};

/// Which WinUI theme dictionary to read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ThemeVariant {
    Light,
    Dark,
    HighContrast,
}

impl ThemeVariant {
    pub fn from_appearance(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::Dark,
            WindowAppearance::Light | WindowAppearance::VibrantLight => Self::Light,
        }
    }
}

/// A shade of the system accent colour, as WinUI's `SystemAccentColor*` keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccentShade {
    Base,
    Light1,
    Light2,
    Light3,
    Dark1,
    Dark2,
    Dark3,
}

/// A Windows system colour, as WinUI's `SystemColor*Color` keys (high contrast).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemColor {
    ButtonFace,
    ButtonText,
    GrayText,
    Highlight,
    HighlightText,
    Hotlight,
    Window,
    WindowText,
}

/// Where a colour comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Source {
    Argb(u32),
    Accent(AccentShade),
    System(SystemColor),
}

/// A colour with the brush opacity WinUI applies on top of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint {
    pub source: Source,
    pub opacity: f32,
}

/// A vertical gradient brush. WinUI uses these for control borders: `extent` is
/// set when the gradient ends a fixed number of pixels from the top, so all
/// but a thin edge is the last stop. `flipped` puts that edge at the bottom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gradient {
    pub stops: &'static [(f32, Paint)],
    pub flipped: bool,
    pub extent: Option<f32>,
}

/// One resolved theme resource.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Resource {
    Paint(Paint),
    Gradient(Gradient),
    /// Left, top, right, bottom.
    Edges([f32; 4]),
    /// Top-left, top-right, bottom-right, bottom-left.
    Radius([f32; 4]),
    Number(f32),
    /// Glyphs, font family lists, durations and other strings.
    Text(&'static str),
}

/// A control border: the colour of the whole stroke, and the colour of its
/// one-pixel elevation edge, which WinUI draws lighter on top (or darker at
/// the bottom of accent controls).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub color: Hsla,
    pub edge: Hsla,
    pub edge_at_bottom: bool,
}

/// The active WinUI theme. Set by [`crate::init`]; change it with
/// [`WinUiTheme::set_variant`].
#[derive(Clone, Debug)]
pub struct WinUiTheme {
    pub variant: ThemeVariant,
    pub accent: AccentPalette,
    pub system: SystemColors,
    pub font_family: gpui_kit::SharedString,
    /// Resources looked up before the theme's own.
    pub resources: ThemeResources,
}

impl Global for WinUiTheme {}

impl WinUiTheme {
    pub fn new(variant: ThemeVariant) -> Self {
        Self {
            variant,
            accent: AccentPalette::system(),
            system: SystemColors::system(),
            font_family: system::font_family().into(),
            resources: ThemeResources::default(),
        }
    }

    /// Whether surfaces are dark. High contrast follows the system window colour.
    pub fn is_dark(&self) -> bool {
        match self.variant {
            ThemeVariant::Light => false,
            ThemeVariant::Dark => true,
            ThemeVariant::HighContrast => self.paint(Paint { source: Source::System(SystemColor::Window), opacity: 1. }).l < 0.5,
        }
    }

    /// The theme in force: the app's, or that of the [`crate::RequestedTheme`] being drawn.
    pub fn global(cx: &App) -> &Self {
        crate::requested_theme::scoped(cx).unwrap_or_else(|| Self::app(cx))
    }

    /// The app's own theme, whatever part of the window is being drawn.
    pub fn app(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    /// Switches the theme and pushes it into gpui-base's tokens.
    pub fn set_variant(variant: ThemeVariant, cx: &mut App) {
        let resources = cx.try_global::<Self>().map(|theme| theme.resources.clone()).unwrap_or_default();
        let theme = Self { resources, ..Self::new(variant) };
        crate::base_tokens::apply(&theme, cx);
        cx.set_global(theme);
        cx.refresh_windows();
    }

    /// Sets the resources the whole app looks up before the theme's own, such as
    /// [`ThemeResources::compact`]; [`crate::Resources`] does it for one part.
    pub fn set_resources(resources: ThemeResources, cx: &mut App) {
        let theme = Self { resources, ..Self::app(cx).clone() };
        crate::base_tokens::apply(&theme, cx);
        cx.set_global(theme);
        cx.refresh_windows();
    }

    /// A raw resource from the active theme dictionary.
    pub fn resource(&self, key: &str) -> Option<Resource> {
        if let Some(resource) = self.resources.get(key) {
            return Some(resource);
        }
        match self.variant {
            ThemeVariant::Light => generated::light(key),
            ThemeVariant::Dark => generated::dark(key),
            ThemeVariant::HighContrast => generated::high_contrast(key),
        }
    }

    /// A colour resource. For a gradient brush, its dominant (last) stop.
    pub fn color(&self, key: &str) -> Hsla {
        match self.resource(key) {
            Some(Resource::Paint(paint)) => self.paint(paint),
            Some(Resource::Gradient(gradient)) => self.stroke_of(gradient).color,
            other => missing(key, other),
        }
    }

    /// A border brush as a [`Stroke`]; a plain colour has an edge of the same colour.
    pub fn stroke(&self, key: &str) -> Stroke {
        match self.resource(key) {
            Some(Resource::Gradient(gradient)) => self.stroke_of(gradient),
            Some(Resource::Paint(paint)) => {
                let color = self.paint(paint);
                Stroke { color, edge: color, edge_at_bottom: false }
            }
            other => {
                let color = missing(key, other);
                Stroke { color, edge: color, edge_at_bottom: false }
            }
        }
    }

    /// A thickness resource as left, top, right, bottom pixels.
    pub fn edges(&self, key: &str) -> [Pixels; 4] {
        match self.resource(key) {
            Some(Resource::Edges(e)) => e.map(px),
            other => {
                missing(key, other);
                [px(0.); 4]
            }
        }
    }

    /// A corner radius resource (WinUI's are uniform).
    pub fn radius(&self, key: &str) -> Pixels {
        match self.resource(key) {
            Some(Resource::Radius(r)) => px(r[0]),
            other => {
                missing(key, other);
                px(0.)
            }
        }
    }

    /// The first family of the symbol (icon) font, Segoe Fluent Icons on Windows 11.
    pub fn symbol_font(&self) -> SharedString {
        #[cfg(target_family = "wasm")]
        return crate::web::ICON_FAMILY.into();
        #[cfg(not(target_family = "wasm"))]
        match self.resource(keys::SYMBOL_THEME_FONT_FAMILY) {
            Some(Resource::Text(t)) => t.split(',').next().unwrap_or(t).trim().to_string().into(),
            _ => "Segoe Fluent Icons".into(),
        }
    }

    pub fn number(&self, key: &str) -> f32 {
        match self.resource(key) {
            Some(Resource::Number(n)) => n,
            other => {
                missing(key, other);
                0.
            }
        }
    }

    fn stroke_of(&self, gradient: Gradient) -> Stroke {
        let first = gradient.stops.first().map(|(_, p)| self.paint(*p));
        let last = gradient.stops.last().map(|(_, p)| self.paint(*p));
        let color = last.unwrap_or_default();
        // only pixel-extent gradients have a crisp edge; others read as one colour
        let edge = if gradient.extent.is_some() { first.unwrap_or(color) } else { color };
        Stroke { color, edge, edge_at_bottom: gradient.flipped }
    }

    pub fn paint(&self, paint: Paint) -> Hsla {
        let argb = match paint.source {
            Source::Argb(argb) => argb,
            Source::Accent(shade) => 0xff00_0000 | self.accent.shade(shade),
            Source::System(color) => 0xff00_0000 | self.system.get(color),
        };
        let mut color: Hsla = Rgba {
            r: ((argb >> 16) & 0xff) as f32 / 255.,
            g: ((argb >> 8) & 0xff) as f32 / 255.,
            b: (argb & 0xff) as f32 / 255.,
            a: (argb >> 24) as f32 / 255.,
        }
        .into();
        color.a *= paint.opacity;
        color
    }
}

fn missing(key: &str, found: Option<Resource>) -> Hsla {
    debug_assert!(false, "winui theme resource {key:?} is missing or has the wrong type: {found:?}");
    Hsla::default()
}

/// Shorthand for `WinUiTheme::global(cx)`.
pub trait ActiveWinUiTheme {
    fn winui(&self) -> &WinUiTheme;
}

impl ActiveWinUiTheme for App {
    fn winui(&self) -> &WinUiTheme {
        WinUiTheme::global(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme(variant: ThemeVariant) -> WinUiTheme {
        WinUiTheme {
            variant,
            accent: AccentPalette::WINDOWS_DEFAULT,
            system: SystemColors::HIGH_CONTRAST_BLACK,
            font_family: "Segoe UI".into(),
            resources: ThemeResources::default(),
        }
    }

    const VARIANTS: [ThemeVariant; 3] = [ThemeVariant::Light, ThemeVariant::Dark, ThemeVariant::HighContrast];

    #[test]
    fn every_button_resource_resolves_in_every_theme() {
        for variant in VARIANTS {
            let t = theme(variant);
            for prefix in ["Button", "AccentButton", "SubtleButton"] {
                for part in ["Background", "Foreground", "BorderBrush"] {
                    for state in ["", "PointerOver", "Pressed", "Disabled"] {
                        let key = format!("{prefix}{part}{state}");
                        assert!(
                            matches!(t.resource(&key), Some(Resource::Paint(_) | Resource::Gradient(_))),
                            "{variant:?} {key}"
                        );
                    }
                }
            }
            assert!(matches!(t.resource(keys::BUTTON_PADDING), Some(Resource::Edges(_))));
            assert!(matches!(t.resource(keys::CONTROL_CORNER_RADIUS), Some(Resource::Radius(_))));
        }
    }

    #[test]
    fn the_keys_gpui_base_is_fed_from_resolve_in_every_theme() {
        for variant in VARIANTS {
            let t = theme(variant);
            for key in [keys::ACCENT_FILL_COLOR_DEFAULT_BRUSH, keys::ACCENT_FILL_COLOR_SELECTED_TEXT_BACKGROUND_BRUSH, keys::CARD_BACKGROUND_FILL_COLOR_DEFAULT, keys::CONTROL_CORNER_RADIUS, keys::CONTROL_FILL_COLOR_DEFAULT, keys::CONTROL_FILL_COLOR_SECONDARY, keys::CONTROL_STROKE_COLOR_DEFAULT, keys::FOCUS_STROKE_COLOR_OUTER, keys::OVERLAY_CORNER_RADIUS, keys::SOLID_BACKGROUND_FILL_COLOR_BASE, keys::SUBTLE_FILL_COLOR_SECONDARY, keys::SYSTEM_FILL_COLOR_CRITICAL, keys::TEXT_FILL_COLOR_PRIMARY, keys::TEXT_FILL_COLOR_SECONDARY, keys::TEXT_ON_ACCENT_FILL_COLOR_PRIMARY] {
                assert!(t.resource(key).is_some(), "{variant:?} {key}");
            }
        }
    }

    #[test]
    fn high_contrast_never_shows_winui_placeholders() {
        let t = theme(ThemeVariant::HighContrast);
        for key in [keys::SOLID_BACKGROUND_FILL_COLOR_BASE, keys::TEXT_FILL_COLOR_PRIMARY, keys::CARD_BACKGROUND_FILL_COLOR_DEFAULT] {
            assert!(!matches!(t.resource(key), Some(Resource::Paint(Paint { source: Source::Argb(0xffff_0000), .. }))), "{key}");
        }
    }

    #[test]
    fn values_match_winui() {
        let dark = theme(ThemeVariant::Dark);
        let light = theme(ThemeVariant::Light);
        assert_eq!(dark.resource(keys::BUTTON_BACKGROUND), Some(Resource::Paint(Paint { source: Source::Argb(0x0fff_ffff), opacity: 1. })));
        assert_eq!(light.resource(keys::BUTTON_BACKGROUND), Some(Resource::Paint(Paint { source: Source::Argb(0xb3ff_ffff), opacity: 1. })));
        assert_eq!(dark.edges(keys::BUTTON_PADDING), [px(11.), px(5.), px(11.), px(6.)]);
        assert_eq!(dark.radius(keys::CONTROL_CORNER_RADIUS), px(4.));
    }

    #[test]
    fn accent_buttons_follow_the_accent_and_put_their_edge_at_the_bottom() {
        let mut dark = theme(ThemeVariant::Dark);
        dark.accent = AccentPalette::from_base(0xff0000);
        let red = dark.paint(Paint { source: Source::Accent(AccentShade::Light2), opacity: 1. });
        assert_eq!(dark.color(keys::ACCENT_BUTTON_BACKGROUND), red);
        assert!(dark.stroke(keys::ACCENT_BUTTON_BORDER_BRUSH).edge_at_bottom);
        assert!(!dark.stroke(keys::BUTTON_BORDER_BRUSH).edge_at_bottom);
    }
}
