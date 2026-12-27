//! WinUI's LayoutPanel.
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Bounds, Context, Entity, FontWeight, SharedString, Size, Window, point, px, size};
use gpui_kit_winui::tokens::keys;
use gpui_kit_winui::{
    ActiveWinUiTheme as _, Arranged, LayoutPanel, RadioButton, RepeaterLayout, Slider, SliderEvent, SliderState, TickPlacement,
};

use crate::{Gallery, sample};
use gpui_kit_winui::zoom::{Div, div};

/// The tiles after the featured one, with their heights.
const TILES: [(&str, f32); 8] = [
    ("Second", 72.),
    ("Third (taller)", 92.),
    ("Fourth", 80.),
    ("Fifth", 64.),
    ("Sixth (taller)", 88.),
    ("Seventh", 68.),
    ("Eighth", 76.),
    ("Ninth (taller)", 96.),
];

/// State the page's samples keep between frames.
pub(crate) struct State {
    stack: bool,
    spacing: Entity<SliderState>,
}

impl State {
    pub(crate) fn new(_window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        let spacing = cx.new(|_| SliderState::new().min(0.).max(24.).step(2.).default_value(8.));
        cx.subscribe(&spacing, |_, _, _: &SliderEvent, cx| cx.notify()).detach();
        Self { stack: false, spacing }
    }
}

/// WinUI Gallery's FeaturedTileLayout: the first child across the panel, then
/// pairs in two equal columns, each pair as tall as the taller one.
fn featured_tile(available: f32, count: usize, spacing: f32, size_of: &mut dyn FnMut(usize) -> Size<f32>) -> Arranged {
    let width = if available.is_finite() { available } else { 520. };
    let column = ((width - spacing) / 2.).max(0.);
    let mut rects = Vec::with_capacity(count);
    let mut y = 0.;
    if count > 0 {
        y = size_of(0).height;
        rects.push(Bounds::new(point(0., 0.), size(width, y)));
    }
    for first in (1..count).step_by(2) {
        y += spacing;
        let pair = first..(first + 2).min(count);
        let height = pair.clone().map(|i| size_of(i).height).fold(0., f32::max);
        rects.extend(pair.map(|i| Bounds::new(point((i - first) as f32 * (column + spacing), y), size(column, height))));
        y += height;
    }
    Arranged { rects, extent: size(width, y) }
}

impl Gallery {
    pub(crate) fn layout_panel_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let stack = self.layout_panel.stack;
        let spacing = self.layout_panel.spacing.read(cx).value().end();
        let t = cx.winui();
        let stroke = t.color(keys::CARD_STROKE_COLOR_DEFAULT_BRUSH);
        let fill = t.color(keys::CONTROL_FILL_COLOR_DEFAULT_BRUSH);
        let accent = t.color(keys::ACCENT_FILL_COLOR_DEFAULT_BRUSH);
        let on_accent = t.color(keys::TEXT_ON_ACCENT_FILL_COLOR_PRIMARY_BRUSH);
        let on_accent_secondary = t.color(keys::TEXT_ON_ACCENT_FILL_COLOR_SECONDARY_BRUSH);
        let radius = t.radius(keys::CONTROL_CORNER_RADIUS);

        let text = |text: &'static str| div().text_size(px(14.)).line_height(px(19.)).child(text);
        // a fixed height is centred in a taller slot, the content in the height
        let tile = |height: f32| -> Div { div().h(px(height)).my_auto().flex().flex_col().justify_center().rounded(radius) };
        let featured = tile(96.)
            .p(px(16.))
            .bg(accent)
            .child(text("Featured item").font_weight(FontWeight::SEMIBOLD).text_color(on_accent))
            .child(text("The first child spans the available width.").text_color(on_accent_secondary));
        let layout = if stack {
            RepeaterLayout::Stack { vertical: true, spacing }
        } else {
            RepeaterLayout::custom(move |available, count, size_of| featured_tile(available.width, count, spacing, size_of))
        };
        let panel = LayoutPanel::new("LayoutPanel1")
            .layout(layout)
            .w_full()
            .min_w_0()
            .max_w(px(560.))
            .border_1()
            .border_color(stroke)
            .rounded(radius)
            .p(px(12.))
            .child(featured)
            .children(TILES.map(|(label, height)| tile(height).p(px(12.)).bg(fill).child(text(label))));

        let radios = [("Featured tile", false), ("Vertical stack", true)].map(|(label, value)| {
            let this = this.clone();
            RadioButton::new(SharedString::from(format!("layout-panel-{label}"))).label(label).checked(stack == value).on_click(move |_, cx| {
                this.update(cx, |g, cx| {
                    g.layout_panel.stack = value;
                    cx.notify();
                })
                .ok();
            })
        });
        let options = div()
            .w(px(220.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(div().flex().flex_col().gap(px(8.)).child(text("Layout")).children(radios))
            .child(
                Slider::new("LayoutPanelSpacing", &self.layout_panel.spacing)
                    .header("Spacing")
                    .ticks(2., TickPlacement::Inline)
                    .w(px(220.)),
            )
            .child(text("LayoutPanel also applies its BorderBrush, BorderThickness, CornerRadius, and Padding around the layout."));
        vec![self.example(
            "layout-panel",
            sample(include_str!("../../samples/LayoutPanelCustomLayout.txt"), &[]),
            panel,
            None,
            Some(options.into_any_element()),
            cx,
        )]
    }
}
