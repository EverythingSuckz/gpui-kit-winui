use std::sync::{Arc, OnceLock};

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Image, ImageFormat, Window, img, px};
use gpui_kit_winui::{Button, TeachingTip, TeachingTipPlacement};

use crate::{Gallery, sample};
use gpui_kit_winui::zoom::div;

// sunset.jpg is 400x266, scaled to the widest tip's inside (336 - 16 - 2)
const HERO_WIDTH: f32 = 318.;
const HERO_HEIGHT: f32 = HERO_WIDTH * 266. / 400.;

/// State the page's samples keep between frames.
pub(crate) struct State {
    open: [bool; 3],
}

impl State {
    pub(crate) fn new(_window: &mut Window, _cx: &mut Context<Gallery>) -> Self {
        Self { open: [false; 3] }
    }
}

fn sunset() -> Arc<Image> {
    static IMAGE: OnceLock<Arc<Image>> = OnceLock::new();
    IMAGE
        .get_or_init(|| {
            Arc::new(Image::from_bytes(
                ImageFormat::Jpeg,
                include_bytes!("../../assets/sunset.jpg").to_vec(),
            ))
        })
        .clone()
}

impl Gallery {
    pub(crate) fn teaching_tip_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let set = |index: usize, open: bool| {
            let this = this.clone();
            move |cx: &mut gpui_kit::App| {
                this.update(cx, |g, cx| {
                    g.teaching_tip.open[index] = open;
                    cx.notify();
                })
                .ok();
            }
        };
        let show = |id: &'static str, index: usize| {
            let set = set(index, true);
            Button::new(id).label("Show TeachingTip").on_click(move |_, _, cx| set(cx))
        };
        let tip = |id: &'static str, index: usize| {
            let set = set(index, false);
            TeachingTip::new(id)
                .title("This is the title")
                .subtitle("And this is the subtitle")
                .open(self.teaching_tip.open[index])
                .on_closed(move |_, _, cx| set(cx))
        };

        let targeted = tip("teaching-tip-targeted", 0)
            .icon("\u{e72c}")
            .target(show("teaching-tip-show-targeted", 0));
        let untargeted = div().flex().child(show("teaching-tip-show-untargeted", 1)).child(
            tip("teaching-tip-untargeted", 1)
                .action_button("Action button")
                .close_button("Close button")
                .is_light_dismiss_enabled(true)
                .placement_margin(px(20.))
                .preferred_placement(TeachingTipPlacement::Auto),
        );
        let hero = tip("teaching-tip-hero", 2)
            .preferred_placement(TeachingTipPlacement::Bottom)
            .target(show("teaching-tip-show-hero", 2))
            .hero_content(|corners| {
                img(sunset())
                    .w(px(HERO_WIDTH))
                    .h(px(HERO_HEIGHT))
                    .rounded_tl(corners.top_left)
                    .rounded_tr(corners.top_right)
                    .rounded_bl(corners.bottom_left)
                    .rounded_br(corners.bottom_right)
            })
            .content(div().pt(px(16.)).child("Description can go here"));

        vec![
            self.example(
                "teaching-tip-targeted",
                sample(include_str!("../../samples/TeachingTipTargeted.txt"), &[]),
                targeted,
                None,
                None,
                cx,
            ),
            self.example(
                "teaching-tip-untargeted",
                sample(include_str!("../../samples/TeachingTipNonTargeted.txt"), &[]),
                untargeted,
                None,
                None,
                cx,
            ),
            self.example(
                "teaching-tip-hero",
                sample(include_str!("../../samples/TeachingTipHero.txt"), &[]),
                hero,
                None,
                None,
                cx,
            ),
        ]
    }
}
