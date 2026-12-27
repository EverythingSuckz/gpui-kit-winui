//! WinUI Gallery's AnnotatedScrollBar page.
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Entity, Hsla, SharedString, Window, px, rgb, size};
use gpui_kit_winui::{
    AnnotatedScrollBar, AnnotatedScrollBarLabel, ItemsRepeater, RepeaterLayout, ScrollBarVisibility, ScrollView, ScrollViewState, Slider,
    SliderState,
};

use crate::{Gallery, body, sample};
use gpui_kit_winui::zoom::div;

// AzureCount and the rest, with Colors' values
const SECTIONS: [(&str, u32, usize); 5] =
    [("Azure", 0xf0ffff, 32), ("Crimson", 0xdc143c, 50), ("Cyan", 0x00ffff, 8), ("Fuchsia", 0xff00ff, 70), ("Gold", 0xffd700, 90)];
// an item with its margin of 4, and the repeater's own margin
const ITEM_W: f32 = 120.;
const ITEM_H: f32 = 90.;
const REPEATER_MARGIN: f32 = 2.;
// four columns, which is all the room the sample's grid asks for
const VIEW_WIDTH: f32 = 4. * ITEM_W + 2. * REPEATER_MARGIN;

/// State the page's samples keep between frames.
pub(crate) struct State {
    view: Entity<ScrollViewState>,
    max_height: Entity<SliderState>,
}

impl State {
    pub(crate) fn new(_window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        Self {
            view: cx.new(|_| ScrollViewState::new()),
            max_height: cx.new(|_| SliderState::new().min(100.).max(500.).default_value(500.)),
        }
    }
}

fn item_count() -> usize {
    SECTIONS.iter().map(|s| s.2).sum()
}

/// The section holding `item`, and past the end the last one.
fn section_of(item: usize) -> usize {
    let mut end = 0;
    SECTIONS
        .iter()
        .position(|s| {
            end += s.2;
            item < end
        })
        .unwrap_or(SECTIONS.len() - 1)
}

/// `GetOffsetOfItem`.
fn offset_of(item: usize, per_row: usize) -> f32 {
    ITEM_H * (item / per_row) as f32
}

/// `GetOffsetLabel`: the colour of the last item of the section at `offset`.
fn offset_label(offset: f32, per_row: usize) -> &'static str {
    let mut end = 0;
    for &(name, _, count) in &SECTIONS[..SECTIONS.len() - 1] {
        end += count;
        if offset <= offset_of(end - 1, per_row) {
            return name;
        }
    }
    SECTIONS[SECTIONS.len() - 1].0
}

fn labels(per_row: usize) -> Vec<AnnotatedScrollBarLabel> {
    let mut start = 0;
    SECTIONS
        .iter()
        .map(|&(name, _, count)| {
            let label = AnnotatedScrollBarLabel::new(name, offset_of(start, per_row));
            start += count;
            label
        })
        .collect()
}

impl Gallery {
    pub(crate) fn annotated_scroll_bar_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let state = &self.annotated_scroll_bar;
        let width = state.view.read(cx).viewport().0;
        let width = if width > 0. { width } else { VIEW_WIDTH };
        // ItemsRepeater.ActualWidth / ItemWidth
        let per_row = (((width - 2. * REPEATER_MARGIN) / ITEM_W) as usize).max(1);
        let max_height = state.max_height.read(cx).value().end();

        let swatches = ItemsRepeater::new("itemsRepeater", item_count(), |i, _, _| {
            let color: Hsla = rgb(SECTIONS[section_of(i)].1).into();
            div().size_full().p(px(4.)).child(div().size_full().rounded(px(4.)).bg(color)).into_any_element()
        })
        .layout(RepeaterLayout::UniformGrid { min_item: Some(size(ITEM_W, ITEM_H)), min_row_spacing: 0., min_column_spacing: 0. })
        .item_size(|_, _, _| size(ITEM_W, ITEM_H))
        .w_full();
        let view = ScrollView::new("annotated-scroll-view")
            .state(&state.view)
            .vertical_bar(ScrollBarVisibility::Hidden)
            .bg(rgb(0xd3d3d3))
            .rounded(px(4.))
            .w(px(VIEW_WIDTH))
            .min_w_0()
            .h(px(500.))
            .child(div().w_full().p(px(REPEATER_MARGIN)).child(swatches));
        let bar = AnnotatedScrollBar::new("annotatedScrollBar", &state.view)
            .labels(labels(per_row))
            .detail_label(move |offset| SharedString::from(offset_label(offset, per_row)))
            .flex_none()
            .ml(px(4.))
            .mr(px(48.))
            .h(px(max_height));
        let options = div()
            .min_w(px(200.))
            .flex()
            .flex_col()
            .child(body("Changing the AnnotatedScrollBar height refreshes its Labels layout."))
            .child(div().mt(px(10.)).child(body("AnnotatedScrollBar maximum height:")))
            .child(Slider::new("annotated-max-height", &state.max_height).w_full());

        vec![self.example(
            "annotated-scroll-bar",
            sample(include_str!("../../samples/AnnotatedScrollBarLinkedScrollView.txt"), &[("MaxHeight", max_height.to_string())]).wide_options(),
            div().w_full().flex().items_center().child(view).child(bar),
            None,
            Some(options.into_any_element()),
            cx,
        )]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_and_details_follow_the_rows() {
        let offsets: Vec<f32> = labels(4).iter().map(|l| l.scroll_offset).collect();
        assert_eq!(offsets, [0., 720., 1800., 1980., 3600.]);
        assert_eq!(offset_label(630., 4), "Azure");
        assert_eq!(offset_label(720., 4), "Crimson");
        assert_eq!(offset_label(9000., 4), "Gold");
    }
}
