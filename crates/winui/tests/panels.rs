//! The layout panels in gpui's headless window.

use gpui_kit::{Context, InteractiveElement as _, IntoElement, MouseButton, Render, Styled as _, TestAppContext, Window, div, point, px};
use gpui_kit_winui::{Grid, GridLength};

struct Overfull {
    clicks: usize,
}

impl Render for Overfull {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let child = div().size(px(100.)).on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, _| this.clicks += 1));
        Grid::new("grid").rows([GridLength::Px(100.)]).w(px(200.)).h(px(60.)).child_at(0, 0, child)
    }
}

#[gpui_kit::test]
fn a_panel_cuts_off_what_does_not_fit(cx: &mut TestAppContext) {
    cx.update(gpui_kit_winui::init);
    let (view, cx) = cx.add_window_view(|_, _| Overfull { clicks: 0 });
    cx.simulate_click(point(px(20.), px(30.)), Default::default());
    assert_eq!(view.read_with(cx, |v, _| v.clicks), 1);
    cx.simulate_click(point(px(20.), px(80.)), Default::default());
    assert_eq!(view.read_with(cx, |v, _| v.clicks), 1);
}
