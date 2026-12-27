//! WinUI's WrapPanel.
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Axis, Context, Entity, SharedString, Window, px};
use gpui_kit_winui::tokens::keys;
use gpui_kit_winui::{
    ActiveWinUiTheme as _, RadioButton, Slider, SliderEvent, SliderState, TickPlacement, ToggleSwitch, WrapPanel, WrapPanelItemsStretch,
};

use crate::{Gallery, sample};
use gpui_kit_winui::zoom::{Div, div};

/// The first sample's items and their `MinWidth`.
const ITEMS: [(&str, f32); 10] = [
    ("Alpha", 72.),
    ("Beta item", 112.),
    ("Gamma", 88.),
    ("Delta item", 128.),
    ("Epsilon", 80.),
    ("Zeta item", 104.),
    ("Eta", 76.),
    ("Theta item", 120.),
    ("Iota", 92.),
    ("Kappa item", 132.),
];

/// State the page's samples keep between frames.
pub(crate) struct State {
    orientation: Axis,
    item_spacing: Entity<SliderState>,
    line_spacing: Entity<SliderState>,
    padding: Entity<SliderState>,
    stretch_last: bool,
}

impl State {
    pub(crate) fn new(_window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        let mut slider = |value: f32| {
            let state = cx.new(|_| SliderState::new().min(0.).max(24.).step(2.).default_value(value));
            cx.subscribe(&state, |_, _, _: &SliderEvent, cx| cx.notify()).detach();
            state
        };
        Self { orientation: Axis::Horizontal, item_spacing: slider(8.), line_spacing: slider(8.), padding: slider(12.), stretch_last: true }
    }
}

impl Gallery {
    pub(crate) fn wrap_panel_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let state = &self.wrap_panel;
        let (orientation, stretch_last) = (state.orientation, state.stretch_last);
        let value = |s: &Entity<SliderState>| s.read(cx).value().end();
        let (item_spacing, line_spacing, padding) = (value(&state.item_spacing), value(&state.line_spacing), value(&state.padding));
        let t = cx.winui();
        let host_fill = t.color(keys::CARD_BACKGROUND_FILL_COLOR_SECONDARY_BRUSH);
        let host_stroke = t.color(keys::CARD_STROKE_COLOR_DEFAULT_BRUSH);
        let fill = t.color(keys::CONTROL_FILL_COLOR_DEFAULT_BRUSH);
        let stroke = t.color(keys::CONTROL_STROKE_COLOR_DEFAULT_BRUSH);
        let accent = t.color(keys::ACCENT_FILL_COLOR_DEFAULT_BRUSH);
        let on_accent = t.color(keys::TEXT_ON_ACCENT_FILL_COLOR_PRIMARY_BRUSH);
        let radius = t.radius(keys::CONTROL_CORNER_RADIUS);

        let host = || div().w(px(360.)).max_w_full().flex().flex_col().bg(host_fill).border_1().border_color(host_stroke).rounded(radius);
        let item = |text: &'static str| -> Div {
            div()
                .px(px(12.))
                .py(px(8.))
                .bg(fill)
                .border_1()
                .border_color(stroke)
                .rounded(radius)
                .text_size(px(14.))
                .line_height(px(19.))
                .child(text)
        };

        let vertical = orientation == Axis::Vertical;
        let height = if vertical { 360. } else { 200. };
        let panel = host().h(px(height)).child(
            WrapPanel::new("Control1")
                .orientation(orientation)
                .item_spacing(item_spacing)
                .line_spacing(line_spacing)
                .p(px(padding))
                .flex_1()
                .min_h_0()
                .children(ITEMS.map(|(text, min)| item(text).min_w(px(min)))),
        );
        let radios = [("Horizontal", Axis::Horizontal), ("Vertical", Axis::Vertical)].map(|(label, axis)| {
            let this = this.clone();
            RadioButton::new(SharedString::from(format!("wrap-{label}"))).label(label).checked(orientation == axis).on_click(move |_, cx| {
                this.update(cx, |g, cx| {
                    g.wrap_panel.orientation = axis;
                    cx.notify();
                })
                .ok();
            })
        });
        let slider = |id: &'static str, header: &'static str, state: &Entity<SliderState>| {
            Slider::new(id, state).header(header).ticks(2., TickPlacement::Inline).w(px(120.))
        };
        let options = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(div().text_size(px(14.)).line_height(px(19.)).child("Orientation"))
                    .children(radios),
            )
            .child(slider("ItemSpacingSlider", "Item spacing", &state.item_spacing))
            .child(slider("LineSpacingSlider", "Line spacing", &state.line_spacing))
            .child(slider("PaddingSlider", "Padding", &state.padding));
        let number = |v: f32| v.to_string();
        let wrapping = self.example(
            "wrap-basic",
            sample(
                include_str!("../../samples/WrapPanelBasic.txt"),
                &[
                    ("PanelHeight", number(height)),
                    ("Orientation", if vertical { "Vertical" } else { "Horizontal" }.into()),
                    ("ItemSpacing", number(item_spacing)),
                    ("LineSpacing", number(line_spacing)),
                    ("Padding", number(padding)),
                ],
            ),
            panel,
            None,
            Some(options.into_any_element()),
            cx,
        );

        let stretch = if stretch_last { WrapPanelItemsStretch::Last } else { WrapPanelItemsStretch::None };
        let panel = host().child(
            WrapPanel::new("Control2")
                .item_spacing(8.)
                .items_stretch(stretch)
                .p(px(12.))
                .children(["One", "Two", "Three", "Four", "Five"].map(|text| item(text).w(px(72.))))
                .child(item("Final item").bg(accent).text_color(on_accent)),
        );
        let toggle = ToggleSwitch::new("StretchLastItemToggle")
            .header("ItemsStretch")
            .off_content("None")
            .on_content("Last")
            .checked(stretch_last)
            .on_click({
                let this = this.clone();
                move |on, _, cx| {
                    let on = *on;
                    this.update(cx, |g, cx| {
                        g.wrap_panel.stretch_last = on;
                        cx.notify();
                    })
                    .ok();
                }
            });
        let stretching = self.example(
            "wrap-stretch",
            sample(
                include_str!("../../samples/WrapPanelItemsStretch.txt"),
                &[("ItemsStretch", if stretch_last { "Last" } else { "None" }.into())],
            ),
            panel,
            None,
            Some(div().w(px(154.)).h_full().flex().items_center().child(toggle).into_any_element()),
            cx,
        );
        vec![wrapping, stretching]
    }
}
