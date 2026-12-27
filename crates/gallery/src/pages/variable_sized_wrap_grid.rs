//! WinUI's VariableSizedWrapGrid.
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Axis, Context, SharedString, Window, px, rgb};
use gpui_kit_winui::{RadioButton, VariableSizedWrapGrid};

use crate::{Gallery, sample};
use gpui_kit_winui::zoom::div;

/// State the page's samples keep between frames.
pub(crate) struct State {
    orientation: Axis,
}

impl State {
    pub(crate) fn new(_window: &mut Window, _cx: &mut Context<Gallery>) -> Self {
        Self { orientation: Axis::Vertical }
    }
}

impl Gallery {
    pub(crate) fn variable_sized_wrap_grid_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let orientation = self.variable_sized_wrap_grid.orientation;
        let name = if orientation == Axis::Vertical { "Vertical" } else { "Horizontal" };
        let grid = VariableSizedWrapGrid::new("Control1")
            .orientation(orientation)
            .maximum_rows_or_columns(3)
            .item_height(44.)
            .item_width(44.)
            .child(div().bg(rgb(0xff0000)))
            .child_spanned(div().h(px(80.)).bg(rgb(0x0000ff)), 2, 1)
            .child_spanned(div().w(px(80.)).bg(rgb(0x008000)), 1, 2)
            .child_spanned(div().w(px(80.)).h(px(80.)).bg(rgb(0xffff00)), 2, 2)
            .w(px(400.))
            .max_w_full();
        let radios = [("Horizontal", Axis::Horizontal), ("Vertical", Axis::Vertical)].map(|(label, axis)| {
            let this = this.clone();
            RadioButton::new(SharedString::from(format!("vswg-{label}"))).label(label).checked(orientation == axis).on_click(move |_, cx| {
                this.update(cx, |g, cx| {
                    g.variable_sized_wrap_grid.orientation = axis;
                    cx.notify();
                })
                .ok();
            })
        });
        let options = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(div().text_size(px(14.)).line_height(px(19.)).child("Orientation"))
            .children(radios);
        vec![self.example(
            "vswg",
            sample(include_str!("../../samples/VariableSizedWrapGridControl.txt"), &[("Orientation", name.into())]),
            grid,
            None,
            Some(options.into_any_element()),
            cx,
        )]
    }
}
