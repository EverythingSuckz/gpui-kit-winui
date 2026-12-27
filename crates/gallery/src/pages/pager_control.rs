//! WinUI's PagerControl.
use gpui_kit::{AnyElement, App, Context, FontWeight, IntoElement, ParentElement, Styled, WeakEntity, Window, px};
use gpui_kit_winui::{PagerControl, PagerControlButtonVisibility, PagerControlDisplayMode};

use crate::{Gallery, body, sample};
use gpui_kit_winui::zoom::div;

/// State the page's samples keep between frames: each pager's selected page.
pub(crate) struct State {
    basic: usize,
    number_box: usize,
    button_panel: usize,
    unbounded_box: usize,
    unbounded_panel: usize,
}

impl State {
    pub(crate) fn new(_window: &mut Window, _cx: &mut Context<Gallery>) -> Self {
        Self { basic: 2, number_box: 9, button_panel: 4, unbounded_box: 99, unbounded_panel: 99 }
    }
}

fn pager(
    id: &'static str,
    pages: i32,
    selected: usize,
    this: &WeakEntity<Gallery>,
    field: fn(&mut State) -> &mut usize,
) -> PagerControl {
    let this = this.clone();
    PagerControl::new(id).number_of_pages(pages).selected_index(selected).on_selected_index_change(move |index, _, cx: &mut App| {
        let index = *index;
        this.update(cx, |g, cx| {
            *field(&mut g.pager_control) = index;
            cx.notify();
        })
        .ok();
    })
}

/// A pager under its BodyStrongTextBlockStyle caption.
fn captioned(caption: &'static str, pager: PagerControl) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(body(caption).line_height(px(20.)).font_weight(FontWeight::SEMIBOLD))
        .child(pager)
}

impl Gallery {
    pub(crate) fn pager_control_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        use PagerControlButtonVisibility::Visible;
        let this = cx.entity().downgrade();
        let s = &self.pager_control;
        // a pager is centred in the width it's given
        let stack = || div().flex().flex_col().gap(px(20.));

        let basic = pager("pager-basic", 12, s.basic, &this, |s| &mut s.basic).prefix_text("Page").suffix_text("of");

        let number_box = pager("pager-number-box", 50, s.number_box, &this, |s| &mut s.number_box)
            .display_mode(PagerControlDisplayMode::NumberBox)
            .prefix_text("Page")
            .suffix_text("of");
        let button_panel = pager("pager-button-panel", 20, s.button_panel, &this, |s| &mut s.button_panel)
            .display_mode(PagerControlDisplayMode::ButtonPanel)
            .first_button_visibility(Visible)
            .previous_button_visibility(Visible)
            .next_button_visibility(Visible)
            .last_button_visibility(Visible);
        let modes = stack().child(captioned("Number box", number_box)).child(captioned("Button panel", button_panel));

        let unbounded_box = pager("pager-unbounded-number-box", -1, s.unbounded_box, &this, |s| &mut s.unbounded_box)
            .display_mode(PagerControlDisplayMode::NumberBox)
            .prefix_text("Page");
        let unbounded_panel = pager("pager-unbounded-button-panel", -1, s.unbounded_panel, &this, |s| &mut s.unbounded_panel)
            .display_mode(PagerControlDisplayMode::ButtonPanel)
            .first_button_visibility(Visible)
            .previous_button_visibility(Visible)
            .next_button_visibility(Visible);
        let unbounded = stack()
            .w_full()
            .child(body(
                "Set NumberOfPages to -1 when the final page is not known. Unbounded pagers omit the total-page count and last-page navigation.",
            ))
            .child(captioned("Number box", unbounded_box))
            .child(captioned("Button panel", unbounded_panel));

        let basic_sample = sample(include_str!("../../samples/PagerControlBasic.txt"), &[]);
        let modes_sample = sample(include_str!("../../samples/PagerControlDisplayModes.txt"), &[]);
        let unbounded_sample = sample(include_str!("../../samples/PagerControlUnbounded.txt"), &[]);
        vec![
            self.example("pager-control-basic", basic_sample, basic, None, None, cx),
            self.example("pager-control-modes", modes_sample, modes, None, None, cx),
            self.example("pager-control-unbounded", unbounded_sample, unbounded, None, None, cx),
        ]
    }
}
