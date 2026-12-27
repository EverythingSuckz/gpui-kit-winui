use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, IntoElement as _, ParentElement as _, Styled as _, Window, px, rgb,
};
use gpui_kit_winui::{Slider, SliderEvent, SliderState, TickPlacement};

use super::grid::{reversed_slider, reversed_state};
use crate::{Gallery, sample};
use gpui_kit_winui::zoom::div;

/// State the page's samples keep between frames.
pub(crate) struct State {
    left: Entity<SliderState>,
    top: Entity<SliderState>,
    z: Entity<SliderState>,
}

impl State {
    pub(crate) fn new(_window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        let mut slider = |max: f32| {
            let state = cx.new(|_| SliderState::new().min(0.).max(max).step(1.).default_value(0.));
            cx.subscribe(&state, |_, _, _: &SliderEvent, cx| cx.notify()).detach();
            state
        };
        let (left, z) = (slider(100.), slider(4.));
        Self { left, top: reversed_state(100., 0., cx), z }
    }
}

impl Gallery {
    pub(crate) fn canvas_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let state = &self.canvas;
        let left = state.left.read(cx).value().end();
        let top = state.top.read(cx).value().end();
        let z = state.z.read(cx).value().end() as i32;

        // (Canvas.Left, Canvas.Top, Canvas.ZIndex, Fill)
        let mut rectangles = [(left, top, z, 0xff0000), (20., 20., 1, 0x0000ff), (40., 40., 2, 0x008000), (60., 60., 3, 0xffff00)];
        rectangles.sort_by_key(|r| r.2);
        // VerticalAlignment="Top"
        let canvas = div().mb_auto().relative().size(px(140.)).bg(rgb(0x808080)).children(
            rectangles.map(|(left, top, _, fill)| div().absolute().left(px(left)).top(px(top)).size(px(40.)).bg(rgb(fill))),
        );

        let options = div()
            .flex()
            .items_start()
            .child(reversed_slider("TopSlider", "Canvas.Top", &state.top, 110., TickPlacement::None))
            .child(
                div()
                    .ml(px(16.))
                    .flex()
                    .flex_col()
                    .child(Slider::new("LeftSlider", &state.left).header("Canvas.Left").w(px(100.)))
                    .child(Slider::new("ZSlider", &state.z).header("Canvas.ZIndex").w(px(100.))),
            );

        let subs = [("Left", left.to_string()), ("Top", top.to_string()), ("Z", z.to_string())];
        vec![self.example(
            "canvas-control",
            sample(include_str!("../../samples/CanvasControl.txt"), &subs),
            canvas,
            None,
            Some(options.into_any_element()),
            cx,
        )]
    }
}
