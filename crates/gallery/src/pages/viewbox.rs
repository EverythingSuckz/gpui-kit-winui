//! WinUI's Viewbox.
use std::sync::{Arc, LazyLock};

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Entity, Image, ImageFormat, ObjectFit, Pixels, SharedString, Size, Window, img, px, rgb,
};
use gpui_kit_winui::{RadioButton, Slider, SliderEvent, SliderState, Stretch, StretchDirection, Viewbox};

use crate::{Gallery, sample};
use gpui_kit_winui::zoom::div;

static SLICES: LazyLock<Arc<Image>> =
    LazyLock::new(|| Arc::new(Image::from_bytes(ImageFormat::Png, include_bytes!("../../assets/Slices.png").to_vec())));

const STRETCHES: [(&str, Stretch); 4] =
    [("None", Stretch::None), ("Fill", Stretch::Fill), ("Uniform", Stretch::Uniform), ("UniformToFill", Stretch::UniformToFill)];

const DIRECTIONS: [(&str, StretchDirection); 3] =
    [("UpOnly", StretchDirection::UpOnly), ("DownOnly", StretchDirection::DownOnly), ("Both", StretchDirection::Both)];

/// State the page's samples keep between frames.
pub(crate) struct State {
    size: Entity<SliderState>,
    stretch: usize,
    direction: usize,
}

impl State {
    pub(crate) fn new(_window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        let size = cx.new(|_| SliderState::new().min(20.).max(300.).step(1.).default_value(200.));
        cx.subscribe(&size, |_, _, _: &SliderEvent, cx| cx.notify()).detach();
        Self { size, stretch: 2, direction: 2 }
    }
}

/// The sample's Border and its StackPanel, built for a scale.
fn content(scale: Size<f32>) -> AnyElement {
    let (x, y) = (scale.width, scale.height);
    // text can't be stretched unevenly in gpui: under Fill it takes the smaller scale and is centred
    let font = x.min(y);
    let rect = |fill: u32| div().w(px(40. * x)).h(px(10. * y)).bg(rgb(fill));
    let side: Pixels = px(15. * x);
    let edge: Pixels = px(15. * y);
    // Gray, 15 thick: drawn as padding, which unlike gpui's borders can differ per axis
    div()
        .flex()
        .flex_col()
        .px(side)
        .py(edge)
        .bg(rgb(0x808080))
        .child(
            div()
                .flex()
                .flex_col()
                .bg(rgb(0xa9a9a9))
                .child(div().flex().children([0x0000ff, 0x008000, 0xff0000, 0xffff00].map(rect)))
                .child(img(SLICES.clone()).self_center().flex_none().w(px(90. * x)).h(px(90. * y)).object_fit(ObjectFit::Fill))
                .child(
                    div().h(px(19. * y)).flex().items_center().justify_center().child(
                        div().whitespace_nowrap().text_size(px(14. * font)).line_height(px(19. * font)).child("This is text."),
                    ),
                ),
        )
        .into_any_element()
}

impl Gallery {
    pub(crate) fn viewbox_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let state = &self.viewbox;
        let (stretch, direction) = (state.stretch, state.direction);
        let side = state.size.read(cx).value().end();
        let viewbox = Viewbox::new("Control1", |scale, _, _| content(scale))
            .stretch(STRETCHES[stretch].1)
            .stretch_direction(DIRECTIONS[direction].1)
            .align_top()
            .mb_auto()
            .w(px(side))
            .h(px(side))
            .flex_none();

        let radios = |header: &'static str, labels: Vec<&'static str>, checked: usize, set: fn(&mut State, usize)| {
            let this = this.clone();
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(div().text_size(px(14.)).line_height(px(19.)).child(header))
                .children(labels.into_iter().enumerate().map(move |(i, label)| {
                    let this = this.clone();
                    RadioButton::new(SharedString::from(format!("{header}-{i}"))).label(label).checked(checked == i).on_click(move |_, cx| {
                        this.update(cx, |g, cx| {
                            set(&mut g.viewbox, i);
                            cx.notify();
                        })
                        .ok();
                    })
                }))
        };
        let options = div()
            .w(px(200.))
            .flex()
            .flex_col()
            .child(Slider::new("SizeSlider", &state.size).header("Width/Height").w(px(200.)))
            .child(radios("Stretch", STRETCHES.map(|s| s.0).to_vec(), stretch, |s, i| s.stretch = i))
            .child(radios("StretchDirection", DIRECTIONS.map(|d| d.0).to_vec(), direction, |s, i| s.direction = i));
        vec![self.example(
            "viewbox",
            sample(
                include_str!("../../samples/ViewboxContentInside.txt"),
                &[
                    ("Size", side.to_string()),
                    ("Stretch", STRETCHES[stretch].0.into()),
                    ("StretchDirection", DIRECTIONS[direction].0.into()),
                ],
            ),
            viewbox,
            None,
            Some(options.into_any_element()),
            cx,
        )]
    }
}
