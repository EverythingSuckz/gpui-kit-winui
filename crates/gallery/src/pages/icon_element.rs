use std::sync::{Arc, OnceLock};

use gpui_kit::{AnyElement, Context, Image, ImageFormat, IntoElement, ParentElement as _, Styled, Window, px};
use gpui_kit_winui::shapes::Geometry;
use gpui_kit_winui::{ActiveWinUiTheme as _, BitmapIcon, Button, Checkbox, FontIcon, ImageIcon, PathIcon, Symbol, SymbolIcon};

use crate::{Gallery, body, sample};
use gpui_kit_winui::zoom::div;

/// State the page's samples keep between frames.
pub(crate) struct State {
    monochrome: bool,
}

impl State {
    pub(crate) fn new(_window: &mut Window, _cx: &mut Context<Gallery>) -> Self {
        Self { monochrome: false }
    }
}

fn slices() -> Arc<Image> {
    static IMAGE: OnceLock<Arc<Image>> = OnceLock::new();
    IMAGE.get_or_init(|| Arc::new(Image::from_bytes(ImageFormat::Png, include_bytes!("../../assets/Slices.png").to_vec()))).clone()
}

// WinUI Gallery loads this one from the web
fn panorama() -> Arc<Image> {
    static IMAGE: OnceLock<Arc<Image>> = OnceLock::new();
    IMAGE
        .get_or_init(|| Arc::new(Image::from_bytes(ImageFormat::Svg, include_bytes!("../../assets/libre-camera-panorama.svg").to_vec())))
        .clone()
}

/// The sample's description (BodyTextBlockStyle) over its icon.
fn described(text: &'static str, icon: impl IntoElement) -> impl IntoElement {
    div().w_full().flex().flex_col().items_start().child(body(text).mb(px(12.))).child(icon)
}

impl Gallery {
    pub(crate) fn icon_element_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let monochrome = self.icon_element.monochrome;
        // the browser has only our icon font
        let mdl2 = if cfg!(target_family = "wasm") { cx.winui().symbol_font() } else { "Segoe MDL2 Assets".into() };

        let checkbox = Checkbox::new("MonochromeButton").label("Monochrome").checked(monochrome).on_click(move |on: &bool, _, cx| {
            let on = *on;
            this.update(cx, |g, cx| {
                g.icon_element.monochrome = on;
                cx.notify();
            })
            .ok();
        });
        let bitmap = self.example(
            "icon-element-bitmap",
            sample(include_str!("../../samples/IconElementBitmapIcon.txt"), &[("ShowAsMonochrome", monochrome.to_string())]),
            described(
                "The ShowAsMonochrome property (true by default) will result in a solid block of the foreground color if the property is set to true and the icon is more than one color. This behavior can be ignored by setting the ShowAsMonochrome property to false.",
                BitmapIcon::new(slices()).show_as_monochrome(monochrome).w(px(50.)),
            ),
            None,
            Some(div().size_full().flex().items_center().child(checkbox).into_any_element()),
            cx,
        );

        let font = self.example(
            "icon-element-font",
            sample(include_str!("../../samples/IconElementFontIcon.txt"), &[]),
            described(
                "Use FontIcon as the icon for a control if you want to specify a Glyph value from a FontFamily. Windows 10 uses the Segoe MDL2 Assets FontFamily and that is what this example is showing.",
                Button::new("ExampleButton1").accessibility_label("ExampleButton1").child(FontIcon::new("\u{e790}").font_family(mdl2)),
            ),
            None,
            None,
            cx,
        );

        let image = self.example(
            "icon-element-image",
            sample(include_str!("../../samples/IconElementImageIconBitmap.txt"), &[]),
            described(
                "To use an ImageIcon as the icon for a control, you can set image that has a file format supported by the Image class. The two examples here show a PNG and SVG image as the icon.",
                Button::new("ImageExample1").accessibility_label("ImageExample1").w(px(100.)).child(ImageIcon::new(slices())),
            ),
            None,
            None,
            cx,
        );

        let svg = self.example(
            "icon-element-svg",
            sample(include_str!("../../samples/IconElementImageIconSvg.txt"), &[]),
            Button::new("ImageExample2").accessibility_label("ImageExample2").child(ImageIcon::new(panorama()).w(px(50.))),
            None,
            None,
            cx,
        );

        let data = Geometry::parse("F1 M 16,12 20,2L 20,16 1,16").expect("the sample's path data");
        let path = self.example(
            "icon-element-path",
            sample(include_str!("../../samples/IconElementPathIcon.txt"), &[]),
            described(
                "To use a PathIcon as the icon for a control, you specify the path data of the image you are trying to display. The path data draws a series of connected lines and curves.",
                Button::new("Example1Button").accessibility_label("Example1Button").child(PathIcon::new(data)),
            ),
            None,
            None,
            cx,
        );

        let symbol = self.example(
            "icon-element-symbol",
            sample(include_str!("../../samples/IconElementSymbolIcon.txt"), &[]),
            described(
                "To use a SymbolIcon as the icon for a control, you specify the enum value for the glyph you would like to display. SymbolIcon's enum is based off of icons from the Segoe MDL2 font used by Windows 10.",
                Button::new("AcceptButton")
                    .accessibility_label("AcceptButton")
                    .child(div().flex().flex_col().items_center().child(SymbolIcon::new(Symbol::Accept)).child(body("Accept"))),
            ),
            None,
            None,
            cx,
        );

        vec![bitmap, font, image, svg, path, symbol]
    }
}
