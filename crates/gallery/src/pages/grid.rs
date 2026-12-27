use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, IntoElement as _, ParentElement as _, Styled as _, Window, px, rgb,
};
use gpui_kit_winui::{Grid, GridLength, Slider, SliderEvent, SliderState, TickPlacement};

use crate::{Gallery, body, sample};
use gpui_kit_winui::zoom::{Div, div};

/// A vertical slider with `IsDirectionReversed` under its header, `height` tall together.
pub(super) fn reversed_slider(id: &'static str, header: &'static str, state: &Entity<SliderState>, height: f32, ticks: TickPlacement) -> Div {
    let slider = Slider::new(id, state).vertical().direction_reversed().ticks(1., ticks).accessibility_label(header);
    // the header is a TextBlock with Margin="0,0,0,10", plus SliderHeaderThemeMargin's 4
    div().flex().flex_col().items_start().child(body(header).mb(px(14.))).child(slider.h(px(height - 33.)))
}

/// A state for [`reversed_slider`].
pub(super) fn reversed_state(max: f32, value: f32, cx: &mut Context<Gallery>) -> Entity<SliderState> {
    let mapping = Slider::reversed_mapping(0., max);
    let state = cx.new(|_| SliderState::new().min(0.).max(max).step(1.).mapping(mapping).default_value(value));
    cx.subscribe(&state, |_, _, _: &SliderEvent, cx| cx.notify()).detach();
    state
}

/// State the page's samples keep between frames.
pub(crate) struct State {
    column_spacing: Entity<SliderState>,
    column: Entity<SliderState>,
    row_spacing: Entity<SliderState>,
    row: Entity<SliderState>,
}

impl State {
    pub(crate) fn new(_window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        let mut slider = |max: f32, value: f32| {
            let state = cx.new(|_| SliderState::new().min(0.).max(max).step(1.).default_value(value));
            cx.subscribe(&state, |_, _, _: &SliderEvent, cx| cx.notify()).detach();
            state
        };
        let (column_spacing, column) = (slider(16., 8.), slider(2., 0.));
        Self { column_spacing, column, row_spacing: reversed_state(16., 8., cx), row: reversed_state(2., 0., cx) }
    }
}

impl Gallery {
    pub(crate) fn grid_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let state = &self.grid;
        let column_spacing = state.column_spacing.read(cx).value().end();
        let row_spacing = state.row_spacing.read(cx).value().end();
        let column = state.column.read(cx).value().end() as usize;
        let row = state.row.read(cx).value().end() as usize;

        let rectangle = |fill: u32| div().size(px(50.)).bg(rgb(fill));
        let grid = Grid::new("Control1")
            .columns([GridLength::Px(50.); 3])
            .rows([GridLength::Px(50.); 3])
            .column_spacing(column_spacing)
            .row_spacing(row_spacing)
            .w(px(240.))
            .h(px(160.))
            .bg(rgb(0x808080))
            .child_at(row, column, rectangle(0xff0000))
            .child_at(1, 0, rectangle(0x0000ff))
            .child_at(0, 1, rectangle(0x008000))
            .child_at(1, 1, rectangle(0xffff00));

        let horizontal = |id: &'static str, header: &'static str, state: &Entity<SliderState>| {
            Slider::new(id, state).header(header).ticks(1., TickPlacement::Inline).w(px(98.)).ml(px(16.))
        };
        let vertical = |id: &'static str, header: &'static str, state: &Entity<SliderState>| {
            // the second Auto column is as wide as "RowSpacing"
            reversed_slider(id, header, state, 100., TickPlacement::Inline).min_w(px(75.))
        };
        let pair = |a: Slider, b: Div| div().flex().items_start().gap(px(12.)).child(a).child(b);
        let options = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(body("Grid"))
            .child(pair(
                horizontal("ColumnSpacingSlider", "ColumnSpacing", &state.column_spacing),
                vertical("RowSpacingSlider", "RowSpacing", &state.row_spacing),
            ))
            .child(body("Red block"))
            .child(pair(horizontal("ColumnSlider", "Grid.Column", &state.column), vertical("RowSlider", "Grid.Row", &state.row)));

        let subs = [
            ("Column", column.to_string()),
            ("Row", row.to_string()),
            ("ColumnSpacing", column_spacing.to_string()),
            ("RowSpacing", row_spacing.to_string()),
        ];
        vec![self.example(
            "grid-3x3",
            sample(include_str!("../../samples/Grid3x3.txt"), &subs),
            grid,
            None,
            Some(options.into_any_element()),
            cx,
        )]
    }
}
