use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use gpui_kit::{
    AnyElement, Bounds, Context, Image, ImageFormat, InteractiveElement as _, ParentElement, Pixels,
    StatefulInteractiveElement as _, Styled, Window, canvas, img, px,
};
use gpui_kit_winui::{Button, ToolTip, ToolTipPlacement, tool_tip};
use web_time::Duration;

use crate::{Gallery, body, sample};
use gpui_kit_winui::zoom::div;

// ToolTipService's mouse delay: twice SPI_GETMOUSEHOVERTIME
const SHOW_DELAY: Duration = Duration::from_millis(800);

/// State the page's samples keep between frames.
pub(crate) struct State {
    /// Where the image is in the window: the third tip's PlacementRect.
    image: Rc<Cell<Bounds<Pixels>>>,
}

impl State {
    pub(crate) fn new(_window: &mut Window, _cx: &mut Context<Gallery>) -> Self {
        Self { image: Rc::default() }
    }
}

fn cliff() -> Arc<Image> {
    static IMAGE: OnceLock<Arc<Image>> = OnceLock::new();
    IMAGE.get_or_init(|| Arc::new(Image::from_bytes(ImageFormat::Jpeg, include_bytes!("../../assets/cliff.jpg").to_vec()))).clone()
}

impl Gallery {
    pub(crate) fn tool_tip_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let bounds = self.tool_tip.image.clone();
        let button = div().flex().child(
            div()
                .id("tool-tip-button")
                .child(Button::new("tool-tip-simple").label("Show a simple ToolTip."))
                .tooltip(tool_tip("Simple ToolTip"))
                .tooltip_show_delay(SHOW_DELAY),
        );
        let text = div().flex().child(
            div()
                .id("tool-tip-text")
                .child(body("TextBlock with an offset ToolTip."))
                .tooltip(ToolTip::new("Offset information.").vertical_offset(px(-80.)).build())
                .tooltip_show_delay(SHOW_DELAY),
        );
        let measure = {
            let bounds = bounds.clone();
            canvas(move |b, _, _| bounds.set(b), |_, _, _, _| {}).absolute().top_0().left_0().size_full()
        };
        let image = div().flex().child(
            div()
                .id("textBoxToPlace")
                .relative()
                .child(img(cliff()).w(px(400.)).h(px(266.)))
                .child(measure)
                .tooltip(
                    ToolTip::new("Non-occluding information.")
                        .placement(ToolTipPlacement::Right)
                        .placement_rect(move || bounds.get())
                        .build(),
                )
                .tooltip_show_delay(SHOW_DELAY),
        );
        vec![
            self.example("tool-tip-simple", sample(include_str!("../../samples/ButtonSimpleTooltip.txt"), &[]), button, None, None, cx),
            self.example("tool-tip-offset", sample(include_str!("../../samples/TextblockOffsetTooltip.txt"), &[]), text, None, None, cx),
            self.example("tool-tip-image", sample(include_str!("../../samples/ImageTooltipPlacementrect.txt"), &[]), image, None, None, cx),
        ]
    }
}
