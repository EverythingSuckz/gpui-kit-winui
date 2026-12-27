use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, IntoElement as _, ParentElement as _, SharedString, Styled as _, Window, px, rgb,
};
use gpui_kit_winui::{RadioButton, Slider, SliderEvent, SliderState, TickPlacement};

use crate::{Gallery, body, sample};
use gpui_kit_winui::zoom::div;

/// State the page's samples keep between frames.
pub(crate) struct State {
    horizontal: bool,
    spacing: Entity<SliderState>,
}

impl State {
    pub(crate) fn new(_window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        let spacing = cx.new(|_| SliderState::new().min(0.).max(16.).step(1.).default_value(8.));
        cx.subscribe(&spacing, |_, _, _: &SliderEvent, cx| cx.notify()).detach();
        Self { horizontal: false, spacing }
    }
}

impl Gallery {
    pub(crate) fn stack_panel_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let state = &self.stack_panel;
        let horizontal = state.horizontal;
        let spacing = state.spacing.read(cx).value().end();

        // VerticalAlignment="Top"
        let panel = div()
            .mb_auto()
            .flex()
            .when(!horizontal, |d| d.flex_col())
            .items_start()
            .gap(px(spacing))
            .children([0xff0000, 0x0000ff, 0x008000, 0xffff00].map(|fill| div().flex_none().size(px(40.)).bg(rgb(fill))));

        let orientation = [("Horizontal", true), ("Vertical", false)].map(|(label, value)| {
            let this = this.clone();
            RadioButton::new(SharedString::from(format!("orientation-{label}"))).label(label).checked(horizontal == value).on_click(
                move |_, cx| {
                    this.update(cx, |g, cx| {
                        g.stack_panel.horizontal = value;
                        cx.notify();
                    })
                    .ok();
                },
            )
        });
        let options = div()
            .w(px(120.))
            .flex()
            .flex_col()
            .child(body("Orientation").mb(px(8.)))
            .child(div().flex().flex_col().gap(px(8.)).children(orientation))
            .child(Slider::new("SpacingSlider", &state.spacing).header("Spacing").ticks(1., TickPlacement::Inline).mt(px(12.)));

        let subs = [
            ("Orientation", if horizontal { "Horizontal" } else { "Vertical" }.to_string()),
            ("Direction", if horizontal { ".flex_row()" } else { ".flex_col()" }.to_string()),
            ("Spacing", spacing.to_string()),
        ];
        vec![self.example(
            "stack-panel",
            sample(include_str!("../../samples/StackPanelControl.txt"), &subs),
            panel,
            None,
            Some(options.into_any_element()),
            cx,
        )]
    }
}
