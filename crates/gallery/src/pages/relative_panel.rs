use gpui_kit::{AnyElement, Context, Styled as _, Window, px, rgb};
use gpui_kit_winui::{Relative, RelativePanel};

use crate::{Gallery, sample};
use gpui_kit_winui::zoom::div;

impl Gallery {
    pub(crate) fn relative_panel_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let rectangle = |fill: u32| div().size(px(50.)).bg(rgb(fill));
        let panel = RelativePanel::new("RelativePanel")
            .w(px(300.))
            .child(Relative::named("Rectangle1"), rectangle(0xff0000))
            .child(Relative::named("Rectangle2").right_of("Rectangle1"), rectangle(0x0000ff).ml(px(8.)))
            .child(Relative::named("Rectangle3").align_right_with_panel(), rectangle(0x008000))
            .child(
                Relative::named("Rectangle4").below("Rectangle3").align_horizontal_center_with("Rectangle3"),
                rectangle(0xffff00).mt(px(8.)),
            );
        vec![self.example(
            "relative-panel",
            sample(include_str!("../../samples/RelativePanelControl.txt"), &[]),
            panel,
            None,
            None,
            cx,
        )]
    }
}
