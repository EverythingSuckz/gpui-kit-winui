//! WinUI Gallery's Image page.
use std::sync::Arc;

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Entity, Image, ImageFormat, ObjectFit, SharedString, Window, img, px};
use gpui_kit_winui::{AnimatedImage, AnimatedImageState, Button, NineGridImage, RadioButton};

use crate::{Gallery, body, sample, scenery};
use gpui_kit_winui::zoom::div;

const STRETCHES: [&str; 4] = ["None", "Fill", "Uniform", "UniformToFill"];

/// State the page's samples keep between frames.
pub(crate) struct State {
    treetops: Arc<Image>,
    nine_grid: Arc<Image>,
    svg: Arc<Image>,
    stretch: usize,
    // the three images of the GIF sample: playing, AutoPlay="False", and the
    // one the buttons drive
    gifs: [Entity<AnimatedImageState>; 3],
}

impl State {
    pub(crate) fn new(_window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        let image = |format, bytes: &[u8]| Arc::new(Image::from_bytes(format, bytes.to_vec()));
        let gif = image(ImageFormat::Gif, include_bytes!("../../assets/animated.gif"));
        Self {
            treetops: image(ImageFormat::Jpeg, include_bytes!("../../assets/treetops.jpg")),
            nine_grid: image(ImageFormat::Gif, include_bytes!("../../assets/ninegrid.gif")),
            svg: image(ImageFormat::Svg, include_bytes!("../../assets/MirrorPCConsent.svg")),
            stretch: 0,
            gifs: [true, false, false].map(|auto_play| cx.new(|_| AnimatedImageState::new(gif.clone()).auto_play(auto_play))),
        }
    }
}

impl Gallery {
    pub(crate) fn image_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let state = &self.image;
        let (treetops, nine_grid, svg) = (state.treetops.clone(), state.nine_grid.clone(), state.svg.clone());
        let (stretch, gifs) = (state.stretch, state.gifs.clone());
        // valley.jpg
        let valley = scenery()[4].clone();

        let basic = self.example(
            "image-basic",
            sample(include_str!("../../samples/ImageBasicLocalFile.txt"), &[]),
            img(treetops.clone()).h(px(100.)).flex_none(),
            None,
            None,
            cx,
        );
        let decoded = self.example(
            "image-decoded",
            sample(include_str!("../../samples/ImageDecodedRenderingSize.txt"), &[]),
            img(treetops).h(px(100.)).flex_none(),
            None,
            None,
            cx,
        );

        let stretched = match stretch {
            0 => img(valley).size(px(100.)).flex_none().object_fit(ObjectFit::None).into_any_element(),
            1 => img(valley).size(px(100.)).flex_none().object_fit(ObjectFit::Fill).into_any_element(),
            2 => img(valley).size(px(100.)).flex_none().object_fit(ObjectFit::Contain).into_any_element(),
            // WinUI aligns what overflows to the top left, where Cover would centre it
            _ => div().size(px(100.)).flex_none().overflow_hidden().child(img(valley).h(px(100.))).into_any_element(),
        };
        let options = div().flex().flex_col().gap(px(8.)).child(body("Image stretch mode")).children(
            STRETCHES.into_iter().enumerate().map(|(i, label)| {
                let this = this.clone();
                RadioButton::new(SharedString::from(format!("image-stretch-{i}"))).label(label).checked(stretch == i).on_click(
                    move |_, cx| {
                        this.update(cx, |g, cx| {
                            g.image.stretch = i;
                            cx.notify();
                        })
                        .ok();
                    },
                )
            }),
        );
        let stretching = self.example(
            "image-stretch",
            sample(include_str!("../../samples/ImageStretching.txt"), &[("Stretch", STRETCHES[stretch].into())]),
            stretched,
            None,
            Some(options.into_any_element()),
            cx,
        );

        // the images are centred in a StackPanel as wide as its widest text
        let grid = |image: NineGridImage| div().self_center().child(image);
        let nine = self.example(
            "image-nine-grid",
            sample(include_str!("../../samples/ImageNineGrid.txt"), &[]),
            div()
                .flex()
                .flex_col()
                .child(body("The normal image"))
                .child(grid(NineGridImage::new(nine_grid.clone()).height(px(82.))))
                .child(body("Image stretched evenly"))
                .child(grid(NineGridImage::new(nine_grid.clone()).nine_grid([3.; 4]).height(px(164.))))
                .child(body("Image stretched using nine grid"))
                .child(grid(NineGridImage::new(nine_grid).nine_grid([30., 20., 30., 20.]).height(px(164.)))),
            None,
            None,
            cx,
        );

        let vector = self.example(
            "image-svg",
            sample(include_str!("../../samples/ImageSvg.txt"), &[]),
            img(svg).h(px(100.)).flex_none(),
            None,
            None,
            cx,
        );

        let button = |label: &'static str, act: fn(&mut AnimatedImageState, &mut Context<AnimatedImageState>)| {
            let gif = gifs[2].clone();
            Button::new(SharedString::from(format!("image-gif-{label}"))).label(label).on_click(move |_, _, cx| gif.update(cx, act))
        };
        let playback = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(8.))
            .child(button("Play", AnimatedImageState::play))
            .child(button("Stop", AnimatedImageState::stop));
        let gif = |i: usize| div().child(AnimatedImage::new(&gifs[i]).height(px(40.)));
        let animated = self.example(
            "image-gif",
            sample(include_str!("../../samples/ImageAnimatedGif.txt"), &[]),
            div()
                .w_full()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(12.))
                .child(body("An Image element automatically plays an animated GIF source."))
                .child(gif(0))
                .child(body("Set AutoPlay to False to prevent the GIF from playing automatically."))
                .child(gif(1))
                .child(body("Control playback manually using BitmapImage.Play() and Stop()."))
                .child(gif(2)),
            None,
            Some(playback.into_any_element()),
            cx,
        );

        vec![basic, decoded, stretching, nine, vector, animated]
    }
}
