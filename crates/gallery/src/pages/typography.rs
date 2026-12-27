use gpui_kit::{AnyElement, Context, FontWeight, ImageFormat, IntoElement, ParentElement as _, Styled, img, px};
use gpui_kit_winui::{ActiveWinUiTheme as _, Hyperlink, RichTextBlock, ScrollViewer};

use super::design::{CopyButton, caption, heading, row};
use crate::{Gallery, family, home, sample};
use gpui_kit_winui::zoom::div;

const FONTS: &str = "https://learn.microsoft.com/windows/apps/design/downloads/#fonts";
/// The type ramp: name, optical size, size and line height, SemiBold.
const RAMP: [(&str, &str, f32, f32, bool); 9] = [
    ("Caption", "Small", 12., 16., false),
    ("Body", "Text", 14., 20., false),
    ("Body Strong", "Text", 14., 20., true),
    ("Body Large", "Text", 18., 24., false),
    ("Body Large Strong", "Text", 18., 24., true),
    ("Subtitle", "Display", 20., 28., true),
    ("Title", "Display", 28., 36., true),
    ("Title Large", "Display", 40., 52., true),
    ("Display", "Display", 68., 92., true),
];
// the columns: example, font, size, style
const COLUMNS: [f32; 4] = [272., 136., 112., 194.];

impl Gallery {
    pub(crate) fn typography_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let picture = match cx.winui().is_dark() {
            true => home::cached("typography-dark", ImageFormat::Webp, include_bytes!("../../assets/Design/Typography.dark.webp")),
            false => home::cached("typography-light", ImageFormat::Webp, include_bytes!("../../assets/Design/Typography.light.webp")),
        };
        let canvas = div()
            .relative()
            .flex_none()
            .w(px(750.))
            .h(px(450.))
            .child(img(picture).w(px(735.6)).h(px(450.)))
            .child(self.info_button("ShowTypographyButton1", (650., 60.), "Caption", "", cx))
            .child(self.info_button("ShowTypographyButton2", (190., 280.), "Body", "", cx))
            .child(self.info_button("ShowTypographyButton3", (83., 245.), "Body Strong", "", cx))
            .child(self.info_button("ShowTypographyButton4", (320., 20.), "Title", "", cx))
            .child(self.info_button("ShowTypographyButton5", (160., 110.), "Display", "", cx));

        let table = div()
            .w_full()
            .min_w(px(764.))
            .child(div().flex().mt(px(48.)).mb(px(24.)).children(["Example", "Variable Font", "Size/Line height", "Style"].into_iter().enumerate().map(
                |(i, name)| {
                    let cell = heading(name, cx).flex_none().w(px(COLUMNS[i]));
                    if i == 0 { cell.pl(px(16.)) } else { cell }
                },
            )))
            .children(RAMP.into_iter().enumerate().map(|(i, (name, font, size, line, strong))| {
                let style = format!("{}TextBlockStyle", name.replace(' ', ""));
                let weight = if strong { "SemiBold" } else { "Regular" };
                let optical = match font {
                    "Small" => "Segoe UI Variable Small",
                    "Text" => "Segoe UI Variable Text",
                    _ => "Segoe UI Variable Display",
                };
                row(i % 2 == 0, cx)
                    .py(px(12.))
                    .child(
                        div()
                            .flex_none()
                            .w(px(COLUMNS[0]))
                            .pl(px(16.))
                            .whitespace_nowrap()
                            .font_family(family(optical))
                            .text_size(px(size))
                            .line_height(px(line))
                            .font_weight(if strong { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                            .child(name),
                    )
                    .child(caption(format!("{font}, {weight}")).flex_none().w(px(COLUMNS[1])))
                    .child(caption(format!("{size}/{line} epx")).flex_none().w(px(COLUMNS[2])))
                    .child(caption(style.clone()).flex_none().w(px(COLUMNS[3])).font_family(family("Consolas")))
                    .child(div().mt(px(2.)).ml(px(4.)).mr(px(8.)).child(CopyButton::new(("type-ramp-copy", i), style)))
            }));

        let example = self.example(
            "type-ramp",
            sample(include_str!("../../samples/TypographyTypeRamp.txt"), &[]),
            div()
                .w_full()
                .child(ScrollViewer::new("typography-picture").horizontal(true).vertical(false).child(canvas))
                .child(ScrollViewer::new("typography-table").horizontal(true).vertical(false).child(table)),
            None,
            None,
            cx,
        );
        let intro = RichTextBlock::new("typography-intro").mt(px(4.)).paragraph([
            "Typography helps provide structure and hierarchy to UI. The default font for Windows is ".into(),
            Hyperlink::new("Segoe UI Variable").navigate_uri(FONTS).into(),
            ". Best practice is to use Regular weight for most text, use Semibold for titles. The minimum values should be 12px Regular, 14px Semibold.".into(),
        ]);
        vec![intro.into_any_element(), example]
    }
}
