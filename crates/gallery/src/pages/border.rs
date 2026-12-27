use gpui_kit::{AnyElement, AppContext as _, Context, Entity, IntoElement as _, ParentElement as _, SharedString, Styled as _, Window, px, rgb};
use gpui_kit_winui::{RadioButton, Slider, SliderEvent, SliderState};

use crate::{Gallery, body, sample};
use gpui_kit_winui::zoom::div;

const CHOICES: [&str; 4] = ["Green", "Yellow", "Blue", "White"];
// Colors.Green, Yellow, Blue, White
const BACKGROUNDS: [u32; 4] = [0x008000, 0xffff00, 0x0000ff, 0xffffff];
// Colors.DarkGreen, Gold, DarkBlue, White
const BRUSHES: [u32; 4] = [0x006400, 0xffd700, 0x00008b, 0xffffff];

/// State the page's samples keep between frames.
pub(crate) struct State {
    thickness: Entity<SliderState>,
    background: usize,
    brush: usize,
}

impl State {
    pub(crate) fn new(_window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        let thickness = cx.new(|_| SliderState::new().min(0.).max(10.).step(1.).default_value(2.));
        cx.subscribe(&thickness, |_, _, _: &SliderEvent, cx| cx.notify()).detach();
        Self { thickness, background: 3, brush: 1 }
    }
}

impl Gallery {
    pub(crate) fn border_samples(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let state = &self.border_page;
        let thickness = state.thickness.read(cx).value().end();
        // gpui cuts a border to whole device pixels, WinUI rounds it
        let width = (thickness * window.scale_factor()).round() / window.scale_factor();
        let (background, brush) = (BACKGROUNDS[state.background], BRUSHES[state.brush]);

        // VerticalAlignment="Top"
        let border = div().mb_auto().border(px(width)).border_color(rgb(brush)).bg(rgb(background)).child(
            div().mx(px(8.)).my(px(5.)).text_size(px(18.)).line_height(px(24.)).text_color(rgb(0x000000)).child("Text inside a border"),
        );

        let radios = |header: &'static str, selected: usize, set: fn(&mut Gallery, usize)| {
            let this = this.clone();
            div().flex_1().flex().flex_col().child(body(header).mb(px(8.))).child(div().flex().flex_col().gap(px(8.)).children(
                CHOICES.into_iter().enumerate().map(move |(i, label)| {
                    let this = this.clone();
                    RadioButton::new(SharedString::from(format!("{header}-{i}"))).label(label).checked(selected == i).on_click(
                        move |_, cx| {
                            this.update(cx, |g, cx| {
                                set(g, i);
                                cx.notify();
                            })
                            .ok();
                        },
                    )
                }),
            ))
        };
        let options = div()
            .w(px(248.))
            .flex()
            .flex_col()
            .child(Slider::new("ThicknessSlider", &state.thickness).header("BorderThickness"))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(radios("Background", state.background, |g, i| g.border_page.background = i))
                    .child(radios("BorderBrush", state.brush, |g, i| g.border_page.brush = i)),
            );

        // #AARRGGBB as WinUI writes it, RRGGBBAA as gpui's rgba takes it
        let subs = [
            ("BorderThickness", thickness.to_string()),
            ("BorderBrush", format!("#FF{brush:06X}")),
            ("Background", format!("#FF{background:06X}")),
            ("BorderBrushHex", format!("{brush:06x}ff")),
            ("BackgroundHex", format!("{background:06x}ff")),
        ];
        vec![self.example(
            "border-textblock",
            sample(include_str!("../../samples/BorderAroundTextBlock.txt"), &subs),
            border,
            None,
            Some(options.into_any_element()),
            cx,
        )]
    }
}
