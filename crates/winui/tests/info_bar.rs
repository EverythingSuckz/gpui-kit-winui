//! InfoBar in gpui's headless window.

use gpui_kit::{Context, InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext, Window, div, px};
use gpui_kit_winui::InfoBar;

struct Bar(&'static str);

impl Render for Bar {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let content = div().debug_selector(|| "content".into()).h(px(20.));
        div().w(px(400.)).child(InfoBar::new("bar").title(self.0).child(content))
    }
}

#[gpui_kit::test]
fn content_alone_sits_beside_the_icon(cx: &mut TestAppContext) {
    cx.update(gpui_kit_winui::init);
    let (view, cx) = cx.add_window_view(|_, _| Bar(""));
    let alone = cx.debug_bounds("content").expect("drawn").top();
    view.update(cx, |bar, cx| {
        bar.0 = "Title";
        cx.notify();
    });
    cx.run_until_parked();
    let under_the_title = cx.debug_bounds("content").expect("drawn").top();
    assert!(alone < px(20.), "{alone}");
    assert!(under_the_title >= px(48.), "{under_the_title}");
}
