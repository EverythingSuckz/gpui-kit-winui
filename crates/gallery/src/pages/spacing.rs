use gpui_kit::{AnyElement, Context, FontWeight, ImageFormat, IntoElement, ParentElement as _, Styled, img, px};
use gpui_kit_winui::tokens::keys;
use gpui_kit_winui::{ActiveWinUiTheme as _, RequestedTheme, ScrollViewer};

use super::design::{caption, heading, row, swatch};
use crate::{Gallery, body, home};
use gpui_kit_winui::zoom::div;

const INTRO: [&str; 2] = [
    "The use of consistently sized spacing and gutters semantically groups an experience into separate components. These values map to our rounded corner logic and together help create a cohesive and usable layout. A best practice in design is to use a 4px grid. This means that any spacing or sizing should be a multiple of 4. This helps to create a consistent and harmonious layout and these values are easy to scale.",
    "Below, you can find a few examples of common layout types with highlighted spacing values (in epx).",
];
const ROWS: [(u32, &str); 7] = [
    (4, "Spacing used for compact sizing."),
    (8, "Spacing between UI controls, control + label."),
    (12, "Spacing between control + header, surface and edge text, text sections."),
    (16, "Padding used in list styles, cards."),
    (24, "Spacing between content sections."),
    (36, "Padding on pages."),
    (48, "Spacing between page sections with title."),
];

impl Gallery {
    pub(crate) fn spacing_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = cx.winui();
        let (cards, form) = match t.is_dark() {
            true => (
                home::cached("cards-dark", ImageFormat::Webp, include_bytes!("../../assets/Design/Cards.dark.webp")),
                home::cached("dialog-dark", ImageFormat::Webp, include_bytes!("../../assets/Design/Dialog.dark.webp")),
            ),
            false => (
                home::cached("cards-light", ImageFormat::Webp, include_bytes!("../../assets/Design/Cards.light.webp")),
                home::cached("dialog-light", ImageFormat::Webp, include_bytes!("../../assets/Design/Dialog.light.webp")),
            ),
        };
        let pictures = [("Page with cards layout", cards, 562., 506.), ("Form layout", form, 586., 523.)].map(|(title, picture, w, h)| {
            div()
                .flex_none()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(12.))
                .child(div().text_size(px(20.)).line_height(px(28.)).font_weight(FontWeight::SEMIBOLD).child(title))
                .child(img(picture).w(px(w)).h(px(h)))
        });
        let pictures = ScrollViewer::new("spacing-pictures")
            .horizontal(true)
            .vertical(false)
            .mt(px(22.))
            .child(div().flex().items_start().gap(px(36.)).pb(px(16.)).children(pictures));

        let table = div()
            .w_full()
            .min_w(px(620.))
            .px(px(12.))
            .pt(px(24.))
            .pb(px(12.))
            .child(
                div()
                    .flex()
                    .pl(px(16.))
                    .mb(px(24.))
                    .child(heading("Value", cx).flex_none().w(px(206.)))
                    .child(heading("Usage", cx)),
            )
            .children(ROWS.into_iter().enumerate().map(|(i, (value, usage))| {
                row(i % 2 == 0, cx)
                    .child(body(format!("{value}epx")).flex_none().w(px(86.)).pl(px(16.)))
                    .child(div().flex_none().w(px(136.)).child(swatch(value as f32, cx).rounded(cx.winui().radius(keys::CONTROL_CORNER_RADIUS))))
                    .child(caption(usage).flex_1().min_w_0())
            }));
        let table = RequestedTheme::new(
            self.sample_theme,
            div()
                .mt(px(36.))
                .rounded(px(8.))
                .bg(t.color(keys::SOLID_BACKGROUND_FILL_COLOR_BASE))
                .border_1()
                .border_color(t.color(keys::CARD_STROKE_COLOR_DEFAULT))
                .child(ScrollViewer::new("spacing-table").horizontal(true).vertical(false).child(table)),
        );
        vec![div().children(INTRO.map(body)).into_any_element(), pictures.into_any_element(), table.into_any_element()]
    }
}
