//! ListView's rows as they come and go, driven through gpui's headless window.

use std::time::Duration;

use gpui_kit::{Context, IntoElement, ParentElement as _, Render, ScrollHandle, Styled as _, TestAppContext, VisualTestContext, Window, div, px};
use gpui_kit_winui::ListView;

struct Rows {
    names: Vec<&'static str>,
    scroll: ScrollHandle,
}

impl Render for Rows {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let names = self.names.clone();
        div().w(px(300.)).h(px(400.)).child(
            ListView::new("list")
                .keyed_items(self.names.iter().copied(), move |i| div().h(px(60.)).child(names[i]))
                .track_scroll(&self.scroll)
                .size_full(),
        )
    }
}

fn frame(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

#[gpui_kit::test]
fn the_rows_below_a_removed_one_glide_up(cx: &mut TestAppContext) {
    cx.update(gpui_kit_winui::init);
    let (view, cx) = cx.add_window_view(|_, _| Rows { names: vec!["a", "b", "c", "d"], scroll: ScrollHandle::new() });
    frame(cx);
    let scroll = view.read_with(cx, |v, _| v.scroll.clone());
    let top = |row: usize| (scroll.bounds_for_item(row).unwrap().top() - scroll.bounds().top()).as_f32();
    assert_eq!(top(2), 120.);

    view.update(cx, |v, cx| {
        v.names.remove(1);
        cx.notify();
    });
    frame(cx);
    // the row that went still holds its slot
    let started = top(2);
    assert!((100. ..=120.).contains(&started), "{started}");
    std::thread::sleep(Duration::from_millis(80));
    frame(cx);
    let halfway = top(2);
    assert!((61. ..started).contains(&halfway), "{halfway}");
    std::thread::sleep(Duration::from_millis(600));
    frame(cx);
    frame(cx);
    assert_eq!((top(1), top(2)), (60., 120.), "only b's slot closed");
    assert!(scroll.bounds_for_item(3).is_none());
}
