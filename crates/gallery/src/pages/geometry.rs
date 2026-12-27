use gpui_kit::{AnyElement, Context, ImageFormat, IntoElement, ParentElement as _, Styled, img, px};
use gpui_kit_winui::tokens::keys;
use gpui_kit_winui::{ActiveWinUiTheme as _, RichTextBlock, Run, ScrollViewer};

use super::design::{CopyButton, caption, heading, row, swatch};
use crate::{Gallery, body, family, home, sample};
use gpui_kit_winui::zoom::div;

const INTRO: &str = "Geometry describes the shape, size and position of UI elements on screen. These fundamental design elements help experiences feel coherent across the entire design system. WinUI uses three levels of rounding depending on what UI component is being rounded and how that component is arranged relative to neighboring elements. You can reference built-in corner radii styles using: ";
const ROWS: [(&str, &str, &str); 3] = [
    ("8px", "Top-level containers such as app windows, flyouts, cards and dialogs.", "OverlayCornerRadius"),
    ("4px", "In-page elements such as controls and list backplates.", "ControlCornerRadius"),
    ("0px", "Straight edges that intersect with other straight edges.", "N/a"),
];

impl Gallery {
    pub(crate) fn geometry_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = cx.winui();
        let radii = [t.radius(keys::OVERLAY_CORNER_RADIUS), t.radius(keys::CONTROL_CORNER_RADIUS), px(0.)];
        let picture = match t.is_dark() {
            true => home::cached("geometry-dark", ImageFormat::Webp, include_bytes!("../../assets/Design/Geometry.dark.webp")),
            false => home::cached("geometry-light", ImageFormat::Webp, include_bytes!("../../assets/Design/Geometry.light.webp")),
        };
        let canvas = div()
            .relative()
            .flex_none()
            .w(px(505.))
            .h(px(271.))
            .child(img(picture).w(px(505.)).h(px(271.)))
            .child(self.info_button("ShowGeometryButton1", (16., 16.), "8px", "OverlayCornerRadius", cx))
            .child(self.info_button("ShowGeometryButton2", (16., 148.), "0px", "", cx))
            .child(self.info_button("ShowGeometryButton3", (240., 168.), "4px", "ControlCornerRadius", cx));

        let usage = || div().flex_1().min_w_0().max_w(px(400.));
        let table = div()
            .w_full()
            .min_w(px(764.))
            .child(
                div()
                    .flex()
                    .mt(px(48.))
                    .mb(px(24.))
                    .child(heading("Corner radius", cx).flex_none().w(px(148.)).pl(px(16.)))
                    .child(usage().child(heading("Usage", cx)))
                    .child(heading("Style", cx)),
            )
            .children(ROWS.into_iter().enumerate().map(|(i, (size, text, style))| {
                let row = row(i % 2 == 0, cx)
                    .child(
                        div()
                            .flex_none()
                            .w(px(148.))
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .pl(px(16.))
                            .child(swatch(20., cx).rounded(radii[i]))
                            .child(body(size)),
                    )
                    .child(usage().child(caption(text)))
                    .child(caption(style).flex_none().w(px(160.)).font_family(family("Consolas")));
                match i {
                    2 => row,
                    _ => row.child(div().mt(px(2.)).ml(px(4.)).mr(px(8.)).child(CopyButton::new(style, style))),
                }
            }));

        let example = self.example(
            "geometry",
            sample(include_str!("../../samples/Geometry.txt"), &[]),
            div()
                .w_full()
                .child(ScrollViewer::new("geometry-picture").horizontal(true).vertical(false).child(canvas))
                .child(ScrollViewer::new("geometry-table").horizontal(true).vertical(false).child(table)),
            None,
            None,
            cx,
        );
        let intro = RichTextBlock::new("geometry-intro")
            .paragraph([INTRO.into(), Run::new("cx.winui().radius(\"ControlCornerRadius\")").italic().into(), ".".into()]);
        vec![intro.into_any_element(), example]
    }
}
