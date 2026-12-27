use gpui_kit::{AnyElement, AppContext as _, Context, Entity, IntoElement as _, ParentElement as _, Styled as _, Window, px};
use gpui_kit_winui::tokens::keys;
use gpui_kit_winui::{ActiveWinUiTheme as _, Button, NumberBox, NumberBoxState, Popup, ToggleSwitch};

use crate::{Gallery, sample};
use gpui_kit_winui::zoom::div;

/// State the page's samples keep between frames.
pub(crate) struct State {
    open: bool,
    light_dismiss: bool,
    vertical: Entity<NumberBoxState>,
    horizontal: Entity<NumberBoxState>,
}

impl State {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        let mut offset = |max, value| {
            cx.new(|cx| {
                NumberBoxState::new(window, cx).range(-100., max).small_change(10.).large_change(100.).with_value(value, window, cx)
            })
        };
        Self { open: false, light_dismiss: true, vertical: offset(100., 0.), horizontal: offset(500., 200.) }
    }
}

impl Gallery {
    pub(crate) fn popup_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let state = &self.popup;
        let (open, light_dismiss) = (state.open, state.light_dismiss);
        let (vertical, horizontal) = (state.vertical.read(cx).value(), state.horizontal.read(cx).value());
        let this = cx.entity().downgrade();
        let set_open = move |open: bool| {
            let this = this.clone();
            move |cx: &mut gpui_kit::App| {
                this.update(cx, |g, cx| {
                    g.popup.open = open;
                    cx.notify();
                })
                .ok();
            }
        };
        let (show, hide, closed) = (set_open(true), set_open(false), set_open(false));

        let t = cx.winui();
        let content = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(8.))
            .min_w(px(240.))
            .p(px(16.))
            .bg(t.color(keys::ACRYLIC_BACKGROUND_FILL_COLOR_DEFAULT_BRUSH))
            .border_1()
            .border_color(t.color(keys::SURFACE_STROKE_COLOR_DEFAULT_BRUSH))
            .rounded(t.radius(keys::OVERLAY_CORNER_RADIUS))
            .child(div().text_size(px(16.)).line_height(px(21.)).child("Simple Popup"))
            .child(Button::new("popup-close").label("Close").on_click(move |_, _, cx| hide(cx)));
        let example = div()
            .relative()
            .flex_1()
            .child(Button::new("popup-show").label("Show Popup (using Offset)").on_click(move |_, _, cx| show(cx)))
            .child(
                Popup::new("standard-popup")
                    .open(open)
                    .horizontal_offset(px(horizontal as f32))
                    .vertical_offset(px(vertical as f32))
                    .light_dismiss(light_dismiss)
                    .on_closed(move |_, cx| closed(cx))
                    .child(content),
            );

        let this = cx.entity().downgrade();
        let options = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                ToggleSwitch::new("popup-light-dismiss")
                    .header("IsLightDismissEnabled")
                    .on_content("True")
                    .off_content("False")
                    .checked(light_dismiss)
                    .disabled(open)
                    .on_click(move |on, _, cx| {
                        let on = *on;
                        this.update(cx, |g, cx| {
                            g.popup.light_dismiss = on;
                            cx.notify();
                        })
                        .ok();
                    }),
            )
            .child(NumberBox::new("popup-vertical", &state.vertical).header("VerticalOffset").inline_spin_buttons())
            .child(NumberBox::new("popup-horizontal", &state.horizontal).header("HorizontalOffset").inline_spin_buttons())
            .into_any_element();
        let subs = [
            ("VerticalOffset", vertical.to_string()),
            ("HorizontalOffset", horizontal.to_string()),
            ("IsLightDismissEnabled", if light_dismiss { "True" } else { "False" }.to_string()),
        ];
        let source = sample(include_str!("../../samples/PopupOffsetPositioning.txt"), &subs);
        vec![self.example("popup-offset", source, example, None, Some(options), cx)]
    }
}
