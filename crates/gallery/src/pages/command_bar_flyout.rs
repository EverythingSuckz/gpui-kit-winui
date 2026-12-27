use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use gpui_kit::{
    AnyElement, AppContext as _, Bounds, Context, Entity, Image, ImageFormat, InteractiveElement as _, IntoElement as _, MouseButton,
    ParentElement as _, Pixels, Styled as _, Window, canvas, img, px,
};
use gpui_kit_winui::{AppBarButton, Button, CommandBarFlyout, CommandBarFlyoutPlacement, CommandBarFlyoutState, FlyoutShowMode};

use crate::{Gallery, body, sample};
use gpui_kit_winui::zoom::div;

/// State the page's samples keep between frames.
pub(crate) struct State {
    flyout: Entity<CommandBarFlyoutState>,
    /// Where the image is in the window: the flyout's target.
    image: Rc<Cell<Bounds<Pixels>>>,
    /// The right button went down on the image: a context request is its release.
    right_down: Rc<Cell<bool>>,
    clicked: Option<&'static str>,
}

impl State {
    pub(crate) fn new(_window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        Self { flyout: cx.new(CommandBarFlyoutState::new), image: Rc::default(), right_down: Rc::default(), clicked: None }
    }
}

pub(crate) fn rainier() -> Arc<Image> {
    static IMAGE: OnceLock<Arc<Image>> = OnceLock::new();
    IMAGE.get_or_init(|| Arc::new(Image::from_bytes(ImageFormat::Jpeg, include_bytes!("../../assets/rainier.jpg").to_vec()))).clone()
}

impl Gallery {
    pub(crate) fn command_bar_flyout_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let flyout = self.command_bar_flyout.flyout.clone();
        let image = self.command_bar_flyout.image.clone();
        let clicked = self.command_bar_flyout.clicked;
        let right_down = self.command_bar_flyout.right_down.clone();
        let pressed = right_down.clone();
        let released_out = right_down.clone();

        // ShowMenu: transient for a click, standard for a context request
        let show = {
            let flyout = flyout.clone();
            let image = image.clone();
            move |mode: FlyoutShowMode, cx: &mut gpui_kit::App| {
                let target = image.get();
                flyout.update(cx, |f, cx| f.show_at(target, mode, cx));
            }
        };
        // OnElementClicked
        let command = |id: &'static str, label: &'static str| {
            let this = this.clone();
            AppBarButton::new(id).label(label).on_click(move |_, _, cx| {
                this.update(cx, |g, cx| {
                    g.command_bar_flyout.clicked = Some(label);
                    cx.notify();
                })
                .ok();
            })
        };

        let measure = canvas(move |bounds, _, _| image.set(bounds), |_, _, _, _| {}).absolute().top_0().left_0().size_full();
        let click = show.clone();
        let context = show.clone();
        let button = div()
            .flex()
            .my(px(12.))
            .on_mouse_down(MouseButton::Right, move |_, _, _| pressed.set(true))
            .on_mouse_up_out(MouseButton::Right, move |_, _, _| released_out.set(false))
            .on_mouse_up(MouseButton::Right, move |_, _, cx| {
                if right_down.replace(false) {
                    context(FlyoutShowMode::Standard, cx)
                }
            })
            .on_key_down(move |e, _, cx| {
                let key = e.keystroke.key.as_str();
                if key == "menu" || (key == "f10" && e.keystroke.modifiers.shift) {
                    show(FlyoutShowMode::Standard, cx);
                }
            })
            .child(
                Button::new("command-bar-flyout-image")
                    .accessibility_label("mountain")
                    // Padding="0" inside the 1px border
                    .p(px(1.))
                    .on_click(move |_, _, cx| click(FlyoutShowMode::Transient, cx))
                    .child(div().relative().child(img(rainier()).w(px(451.2)).h(px(300.))).child(measure)),
            );

        let bar = CommandBarFlyout::new(&flyout)
            .placement(CommandBarFlyoutPlacement::RightEdgeAlignedTop)
            .primary_command_with_tooltip(command("command-bar-flyout-share", "Share").icon("\u{e72d}"), "Share")
            .primary_command_with_tooltip(command("command-bar-flyout-save", "Save").icon("\u{e74e}"), "Save")
            .primary_command_with_tooltip(command("command-bar-flyout-delete", "Delete").icon("\u{e74d}"), "Delete")
            .secondary_command(command("command-bar-flyout-resize", "Resize"))
            .secondary_command(command("command-bar-flyout-move", "Move"));

        let example = div()
            .flex()
            .flex_col()
            .child(body("Click or right click the image to open a CommandBarFlyout"))
            .child(button)
            // an empty TextBlock still takes its line
            .child(body(clicked.map_or(String::new(), |label| format!("You clicked: {label}"))).min_h(px(19.)))
            .child(bar);

        vec![self.example(
            "command-bar-flyout",
            sample(include_str!("../../samples/CommandbarflyoutCommandsAppObject.txt"), &[]),
            example.into_any_element(),
            None,
            None,
            cx,
        )]
    }
}
