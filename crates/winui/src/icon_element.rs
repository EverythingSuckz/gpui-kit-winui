//! WinUI's IconElement family: FontIcon, SymbolIcon, BitmapIcon, ImageIcon and PathIcon.
//!
//! None sets a colour of its own: they take the inherited text colour, so an icon follows the
//! states of the control it sits in.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::{
    App, Asset, AvailableSpace, Bounds, Corners, Element, ElementId, Global, GlobalElementId, ImageFormat, ImageId, ImageSource,
    ImgResourceLoader, InspectorElementId, IntoElement, LayoutId, Length, ParentElement as _, Pixels, Refineable as _, RenderImage,
    RenderOnce, Rgba, SMOOTH_SVG_SCALE_FACTOR, SharedString, Size, Style, StyleRefinement, Styled, Window, point, px, relative, size,
};

use crate::ActiveWinUiTheme as _;
use crate::shapes::{Geometry, Path};
use crate::zoom::{Pen, div};

/// `g_ClientCoreFontSize` (icon.cpp): the size of a FontIcon and a SymbolIcon.
const FONT_SIZE: Pixels = px(20.);

/// A glyph from a font, the theme's symbol font unless told otherwise.
#[derive(IntoElement)]
pub struct FontIcon {
    glyph: SharedString,
    family: Option<SharedString>,
    size: Pixels,
    style: StyleRefinement,
}

impl FontIcon {
    pub fn new(glyph: impl Into<SharedString>) -> Self {
        Self { glyph: glyph.into(), family: None, size: FONT_SIZE, style: StyleRefinement::default() }
    }

    /// `FontFamily`.
    pub fn font_family(mut self, family: impl Into<SharedString>) -> Self {
        self.family = Some(family.into());
        self
    }

    /// `FontSize`, 20 by default.
    pub fn font_size(mut self, size: impl Into<Pixels>) -> Self {
        self.size = size.into();
        self
    }
}

impl Styled for FontIcon {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for FontIcon {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let family = self.family.unwrap_or_else(|| cx.winui().symbol_font());
        let mut icon = div()
            .flex_none()
            .font_family(family)
            .text_size(self.size)
            // an icon font's line box is its em
            .line_height(self.size)
            .text_center()
            .child(self.glyph);
        icon.style().refine(&self.style);
        icon
    }
}

/// A [`Symbol`] at 20px.
#[derive(IntoElement)]
pub struct SymbolIcon {
    symbol: Symbol,
    style: StyleRefinement,
}

impl SymbolIcon {
    pub fn new(symbol: Symbol) -> Self {
        Self { symbol, style: StyleRefinement::default() }
    }
}

impl Styled for SymbolIcon {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for SymbolIcon {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut icon = FontIcon::new(self.symbol.glyph().to_string());
        icon.style = self.style;
        icon
    }
}

/// An image shown as a solid silhouette in the foreground colour, or as it is.
/// Without a width or height it fills the width it's given, keeping its shape.
#[derive(IntoElement)]
pub struct BitmapIcon {
    picture: Picture,
}

impl BitmapIcon {
    pub fn new(source: impl Into<ImageSource>) -> Self {
        Self { picture: Picture::new(source.into(), true) }
    }

    /// `ShowAsMonochrome`, true by default.
    pub fn show_as_monochrome(mut self, monochrome: bool) -> Self {
        self.picture.monochrome = monochrome;
        self
    }
}

impl Styled for BitmapIcon {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.picture.style
    }
}

impl RenderOnce for BitmapIcon {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.picture
    }
}

/// An image in its own colours, scaled uniformly into the space it's given.
#[derive(IntoElement)]
pub struct ImageIcon {
    picture: Picture,
}

impl ImageIcon {
    pub fn new(source: impl Into<ImageSource>) -> Self {
        Self { picture: Picture::new(source.into(), false) }
    }
}

impl Styled for ImageIcon {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.picture.style
    }
}

impl RenderOnce for ImageIcon {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.picture
    }
}

/// A [`Geometry`] filled with the foreground colour, at its own coordinates and size.
#[derive(IntoElement)]
pub struct PathIcon {
    data: Geometry,
    style: StyleRefinement,
}

impl PathIcon {
    pub fn new(data: impl Into<Geometry>) -> Self {
        Self { data: data.into(), style: StyleRefinement::default() }
    }
}

impl Styled for PathIcon {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for PathIcon {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut path = Path::new(self.data).foreground_fill();
        path.style().refine(&self.style);
        path
    }
}

/// Bitmaps made from the icons' sources: silhouettes per colour, SVGs per width.
#[derive(Default)]
struct IconImages {
    silhouettes: HashMap<(ImageId, [u8; 4]), Arc<RenderImage>>,
    vectors: HashMap<(u64, u32), Arc<RenderImage>>,
}

impl Global for IconImages {}

/// An SVG drawn in the background, at a scale given in bits.
struct BackgroundVector;

impl Asset for BackgroundVector {
    type Source = (Arc<gpui_kit::Image>, u32);
    type Output = Option<Arc<RenderImage>>;

    fn load((image, scale): Self::Source, cx: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        let renderer = cx.svg_renderer();
        async move { renderer.render_single_frame(&image.bytes, f32::from_bits(scale)).ok() }
    }
}

/// Whether there may be text in the SVG. A packed one doesn't tell.
fn may_have_text(svg: &[u8]) -> bool {
    svg.starts_with(&[0x1f, 0x8b]) || svg.windows(4).any(|word| word == b"text")
}

/// The SVG at `scale` times its own size (gpui renders each at twice that for smoothness).
fn vector(image: &Arc<gpui_kit::Image>, scale: f32, window: &mut Window, cx: &mut App) -> Option<Arc<RenderImage>> {
    let key = (image.id, scale.to_bits());
    if let Some(found) = cx.default_global::<IconImages>().vectors.get(&key) {
        return Some(found.clone());
    }
    // the first text in any SVG has gpui load every installed font
    if may_have_text(&image.bytes) {
        return window.use_asset::<BackgroundVector>(&(image.clone(), scale.to_bits()), cx)?;
    }
    let rendered = cx.svg_renderer().render_single_frame(&image.bytes, scale).ok()?;
    cx.default_global::<IconImages>().vectors.insert(key, rendered.clone());
    Some(rendered)
}

fn svg(source: &ImageSource) -> Option<&Arc<gpui_kit::Image>> {
    match source {
        ImageSource::Image(image) if image.format == ImageFormat::Svg => Some(image),
        _ => None,
    }
}

/// The decoded image and its own size; none while it loads.
fn load(source: &ImageSource, window: &mut Window, cx: &mut App) -> Option<(Arc<RenderImage>, Size<Pixels>)> {
    let (data, density) = match source {
        _ if svg(source).is_some() => (vector(svg(source)?, 1., window, cx)?, SMOOTH_SVG_SCALE_FACTOR),
        ImageSource::Image(image) => (image.clone().use_render_image(window, cx)?, 1.),
        ImageSource::Render(data) => (data.clone(), 1.),
        ImageSource::Custom(load) => (load(window, cx)?.ok()?, 1.),
        ImageSource::Resource(resource) => (window.use_asset::<ImgResourceLoader>(resource, cx)?.ok()?, 1.),
    };
    let pixels = data.size(0);
    let natural = size(px(pixels.width.0 as f32 / density), px(pixels.height.0 as f32 / density));
    Some((data, natural))
}

// CBitmapIcon: the foreground's colour with the image's alpha, faded by the colour's
fn silhouette_pixels(bgra: &[u8], color: [u8; 4]) -> Vec<u8> {
    let [b, g, r, a] = color;
    bgra.as_chunks::<4>().0.iter().flat_map(|pixel| [b, g, r, ((pixel[3] as u16 * a as u16 + 127) / 255) as u8]).collect()
}

fn silhouette(data: &Arc<RenderImage>, color: [u8; 4], cx: &mut App) -> Option<Arc<RenderImage>> {
    let key = (data.id, color);
    let images = cx.default_global::<IconImages>();
    if let Some(found) = images.silhouettes.get(&key) {
        return Some(found.clone());
    }
    let pixels = data.size(0);
    let buffer = silhouette_pixels(data.as_bytes(0)?, color);
    let buffer = image::RgbaImage::from_raw(pixels.width.0 as u32, pixels.height.0 as u32, buffer)?;
    let made = Arc::new(RenderImage::new([image::Frame::new(buffer)]));
    images.silhouettes.insert(key, made.clone());
    Some(made)
}

/// The element's size: what layout fixes, the rest following the image's shape.
/// An image wider than the `room` it has shrinks into it.
fn measure(natural: Size<Pixels>, known: Size<Option<Pixels>>, room: Option<Pixels>) -> Size<Pixels> {
    let ratio = |a: Pixels, b: Pixels| if b > px(0.) { a.as_f32() / b.as_f32() } else { 0. };
    match (known.width, known.height) {
        (Some(width), Some(height)) => size(width, height),
        (Some(width), None) => size(width, width * ratio(natural.height, natural.width)),
        (None, Some(height)) => size(height * ratio(natural.width, natural.height), height),
        (None, None) => match room {
            Some(room) if room < natural.width => size(room, room * ratio(natural.height, natural.width)),
            _ => natural,
        },
    }
}

/// Where Stretch="Uniform" puts an image of `natural` size in `bounds`.
fn uniform(natural: Size<Pixels>, bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    if natural.width <= px(0.) || natural.height <= px(0.) {
        return bounds;
    }
    let scale = (bounds.size.width.as_f32() / natural.width.as_f32()).min(bounds.size.height.as_f32() / natural.height.as_f32());
    let fitted = size(natural.width * scale, natural.height * scale);
    let spare = point((bounds.size.width - fitted.width) / 2., (bounds.size.height - fitted.height) / 2.);
    Bounds { origin: bounds.origin + spare, size: fitted }
}

/// The Image inside a BitmapIcon or ImageIcon.
struct Picture {
    source: ImageSource,
    monochrome: bool,
    style: StyleRefinement,
}

impl Picture {
    fn new(source: ImageSource, monochrome: bool) -> Self {
        Self { source, monochrome, style: StyleRefinement::default() }
    }
}

impl Element for Picture {
    type RequestLayoutState = ();
    type PrepaintState = Pen;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let natural = load(&self.source, window, cx).map_or_else(|| size(px(0.), px(0.)), |(_, natural)| natural);
        let mut style = Style::default();
        style.refine(&self.style);
        if style.size.width == Length::Auto && style.size.height == Length::Auto {
            style.size.width = relative(1.).into();
        }
        if style.min_size.width == Length::Auto {
            style.min_size.width = px(0.).into();
        }
        // taffy sizes a leaf from its style, not what it measures, so the shape goes there too
        let definite = |length: Length| length != Length::Auto;
        if natural.height > px(0.) && !(definite(style.size.width) && definite(style.size.height)) {
            style.aspect_ratio.get_or_insert(natural.width.as_f32() / natural.height.as_f32());
        }
        let layout = window.request_measured_layout(style, move |known, available, _, _| {
            let room = match available.width {
                AvailableSpace::Definite(width) => Some(width),
                _ => None,
            };
            measure(natural, known, room)
        });
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) -> Pen {
        Pen::new()
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        pen: &mut Pen,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some((mut data, natural)) = load(&self.source, window, cx) else {
            return;
        };
        let fitted = uniform(natural, bounds);
        // an SVG is drawn again at the size it shows at, so it stays sharp
        if let Some(image) = svg(&self.source).filter(|_| natural.width > px(0.)) {
            let device = fitted.size.width.as_f32() * window.scale_factor();
            let scale = device / (natural.width.as_f32() * SMOOTH_SVG_SCALE_FACTOR);
            if let Some(sharp) = vector(image, scale, window, cx) {
                data = sharp;
            }
        }
        if self.monochrome {
            let color = Rgba::from(window.text_style().color);
            let byte = |v: f32| (v * 255.).round() as u8;
            let Some(made) = silhouette(&data, [byte(color.b), byte(color.g), byte(color.r), byte(color.a)], cx) else {
                return;
            };
            data = made;
        }
        // nothing to do about an image the atlas won't take
        let _ = window.paint_image(pen.bounds(bounds), pen.bounds(fitted), Corners::default(), data, 0, false);
    }
}

macro_rules! symbols {
    ($($name:ident = $glyph:literal,)*) => {
        /// WinUI's `Symbol` enumeration.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Symbol {
            $($name,)*
        }

        impl Symbol {
            /// Every symbol, in the enumeration's order.
            pub const ALL: &[Symbol] = &[$(Symbol::$name,)*];

            /// The code point `CSymbolIcon::ConvertSymbolValueToGlyph` draws for it.
            pub fn glyph(self) -> char {
                match self {
                    $(Symbol::$name => $glyph,)*
                }
            }
        }
    };
}

symbols! {
    Previous = '\u{e892}',
    Next = '\u{e893}',
    Play = '\u{e768}',
    Pause = '\u{e769}',
    Edit = '\u{e70f}',
    Save = '\u{e74e}',
    Clear = '\u{e894}',
    Delete = '\u{e74d}',
    Remove = '\u{e738}',
    Add = '\u{e710}',
    Cancel = '\u{e711}',
    Accept = '\u{e8fb}',
    More = '\u{e712}',
    Redo = '\u{e7a6}',
    Undo = '\u{e7a7}',
    Home = '\u{e80f}',
    Up = '\u{e74a}',
    Forward = '\u{e72a}',
    Back = '\u{e72b}',
    Favorite = '\u{e734}',
    Camera = '\u{e722}',
    Setting = '\u{e713}',
    Video = '\u{e714}',
    Sync = '\u{e895}',
    Download = '\u{e896}',
    Mail = '\u{e715}',
    Find = '\u{e721}',
    Help = '\u{e897}',
    Upload = '\u{e898}',
    Emoji = '\u{e899}',
    TwoPage = '\u{e89a}',
    LeaveChat = '\u{e89b}',
    MailForward = '\u{e89c}',
    Clock = '\u{e823}',
    Send = '\u{e724}',
    Crop = '\u{e7a8}',
    RotateCamera = '\u{e89e}',
    People = '\u{e716}',
    OpenPane = '\u{e8a0}',
    ClosePane = '\u{e89f}',
    World = '\u{e909}',
    Flag = '\u{e7c1}',
    PreviewLink = '\u{e8a1}',
    Globe = '\u{e774}',
    Trim = '\u{e78a}',
    AttachCamera = '\u{e8a2}',
    ZoomIn = '\u{e8a3}',
    Bookmarks = '\u{e8a4}',
    Document = '\u{e8a5}',
    ProtectedDocument = '\u{e8a6}',
    Page = '\u{e729}',
    Bullets = '\u{e8fd}',
    Comment = '\u{e90a}',
    MailFilled = '\u{e8a8}',
    ContactInfo = '\u{e779}',
    HangUp = '\u{e778}',
    ViewAll = '\u{e8a9}',
    MapPin = '\u{e7b7}',
    Phone = '\u{e717}',
    VideoChat = '\u{e8aa}',
    Switch = '\u{e8ab}',
    Contact = '\u{e77b}',
    Rename = '\u{e8ac}',
    Pin = '\u{e718}',
    MusicInfo = '\u{e90b}',
    Go = '\u{e8ad}',
    Keyboard = '\u{e765}',
    DockLeft = '\u{e90c}',
    DockRight = '\u{e90d}',
    DockBottom = '\u{e90e}',
    Remote = '\u{e8af}',
    Refresh = '\u{e72c}',
    Rotate = '\u{e7ad}',
    Shuffle = '\u{e8b1}',
    List = '\u{ea37}',
    Shop = '\u{e719}',
    SelectAll = '\u{e8b3}',
    Orientation = '\u{e8b4}',
    Import = '\u{e8b5}',
    ImportAll = '\u{e8b6}',
    BrowsePhotos = '\u{e7c5}',
    WebCam = '\u{e8b8}',
    Pictures = '\u{e8b9}',
    SaveLocal = '\u{e78c}',
    Caption = '\u{e8ba}',
    Stop = '\u{e71a}',
    ShowResults = '\u{e8bc}',
    Volume = '\u{e767}',
    Repair = '\u{e90f}',
    Message = '\u{e8bd}',
    Page2 = '\u{e7c3}',
    CalendarDay = '\u{e8bf}',
    CalendarWeek = '\u{e8c0}',
    Calendar = '\u{e787}',
    Character = '\u{e8c1}',
    MailReplyAll = '\u{e8c2}',
    Read = '\u{e8c3}',
    Link = '\u{e71b}',
    Account = '\u{e910}',
    ShowBcc = '\u{e8c4}',
    HideBcc = '\u{e8c5}',
    Cut = '\u{e8c6}',
    Attach = '\u{e723}',
    Paste = '\u{e77f}',
    Filter = '\u{e71c}',
    Copy = '\u{e8c8}',
    Emoji2 = '\u{e76e}',
    Important = '\u{e8c9}',
    MailReply = '\u{e8ca}',
    SlideShow = '\u{e786}',
    Sort = '\u{e8cb}',
    Manage = '\u{e912}',
    AllApps = '\u{e71d}',
    DisconnectDrive = '\u{e8cd}',
    MapDrive = '\u{e8ce}',
    NewWindow = '\u{e78b}',
    OpenWith = '\u{e7ac}',
    ContactPresence = '\u{e8cf}',
    Priority = '\u{e8d0}',
    GoToToday = '\u{e8d1}',
    Font = '\u{e8d2}',
    FontColor = '\u{e8d3}',
    Contact2 = '\u{e8d4}',
    Folder = '\u{e8b7}',
    Audio = '\u{e8d6}',
    Placeholder = '\u{e18a}',
    View = '\u{e890}',
    SetLockScreen = '\u{e7b5}',
    SetTile = '\u{e97b}',
    ClosedCaption = '\u{e7f0}',
    StopSlideShow = '\u{e620}',
    Permissions = '\u{e8d7}',
    Highlight = '\u{e7e6}',
    DisableUpdates = '\u{e8d8}',
    UnFavorite = '\u{e8d9}',
    UnPin = '\u{e77a}',
    OpenLocal = '\u{e8da}',
    Mute = '\u{e74f}',
    Italic = '\u{e8db}',
    Underline = '\u{e8dc}',
    Bold = '\u{e8dd}',
    MoveToFolder = '\u{e8de}',
    LikeDislike = '\u{e8df}',
    Dislike = '\u{e8e0}',
    Like = '\u{e8e1}',
    AlignRight = '\u{e8e2}',
    AlignCenter = '\u{e8e3}',
    AlignLeft = '\u{e8e4}',
    Zoom = '\u{e71e}',
    ZoomOut = '\u{e71f}',
    OpenFile = '\u{e8e5}',
    OtherUser = '\u{e7ee}',
    Admin = '\u{e7ef}',
    Street = '\u{e913}',
    Map = '\u{e707}',
    ClearSelection = '\u{e8e6}',
    FontDecrease = '\u{e8e7}',
    FontIncrease = '\u{e8e8}',
    FontSize = '\u{e8e9}',
    CellPhone = '\u{e8ea}',
    ReShare = '\u{e8eb}',
    Tag = '\u{e8ec}',
    RepeatOne = '\u{e8ed}',
    RepeatAll = '\u{e8ee}',
    OutlineStar = '\u{e734}',
    SolidStar = '\u{e735}',
    Calculator = '\u{e8ef}',
    Directions = '\u{e8f0}',
    Target = '\u{f5f0}',
    Library = '\u{e8f1}',
    PhoneBook = '\u{e780}',
    Memo = '\u{e77c}',
    Microphone = '\u{e720}',
    PostUpdate = '\u{e8f3}',
    BackToWindow = '\u{e73f}',
    FullScreen = '\u{e740}',
    NewFolder = '\u{e8f4}',
    CalendarReply = '\u{e8f5}',
    UnSyncFolder = '\u{e8f6}',
    ReportHacked = '\u{e730}',
    SyncFolder = '\u{e8f7}',
    BlockContact = '\u{e8f8}',
    SwitchApps = '\u{e8f9}',
    AddFriend = '\u{e8fa}',
    TouchPointer = '\u{e7c9}',
    GoToStart = '\u{e8fc}',
    ZeroBars = '\u{e904}',
    OneBar = '\u{e905}',
    TwoBars = '\u{e906}',
    ThreeBars = '\u{e907}',
    FourBars = '\u{e908}',
    Scan = '\u{e8fe}',
    Preview = '\u{e8ff}',
    GlobalNavigationButton = '\u{e700}',
    Share = '\u{e72d}',
    Print = '\u{e749}',
    XboxOneConsole = '\u{e990}',
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols_draw_their_mdl2_glyphs() {
        assert_eq!(Symbol::ALL.len(), 197);
        assert_eq!(Symbol::Previous.glyph(), '\u{e892}');
        assert_eq!(Symbol::Accept.glyph(), '\u{e8fb}');
        assert_eq!(Symbol::Favorite.glyph(), Symbol::OutlineStar.glyph());
        assert_eq!(Symbol::Target.glyph(), '\u{f5f0}');
        assert_eq!(Symbol::Print.glyph(), '\u{e749}');
        assert_eq!(Symbol::XboxOneConsole.glyph(), '\u{e990}');
    }

    #[test]
    fn silhouettes_keep_the_alpha_and_take_the_colour() {
        let pixels = [10, 20, 30, 255, 40, 50, 60, 0, 70, 80, 90, 128];
        assert_eq!(silhouette_pixels(&pixels, [1, 2, 3, 255]), [1, 2, 3, 255, 1, 2, 3, 0, 1, 2, 3, 128]);
        assert_eq!(silhouette_pixels(&pixels, [1, 2, 3, 92])[3], 92);
    }

    #[test]
    fn images_keep_their_shape() {
        let natural = size(px(90.), px(45.));
        let known = |w: Option<f32>, h: Option<f32>| Size { width: w.map(px), height: h.map(px) };
        assert_eq!(measure(natural, known(Some(76.), None), None), size(px(76.), px(38.)));
        assert_eq!(measure(natural, known(None, Some(20.)), None), size(px(40.), px(20.)));
        assert_eq!(measure(natural, known(None, None), None), natural);
        assert_eq!(measure(natural, known(None, None), Some(px(30.))), size(px(30.), px(15.)));
        let bounds = Bounds { origin: point(px(0.), px(0.)), size: size(px(45.), px(45.)) };
        assert_eq!(uniform(natural, bounds), Bounds { origin: point(px(0.), px(11.25)), size: size(px(45.), px(22.5)) });
    }
}
