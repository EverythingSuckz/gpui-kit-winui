//! ItemsView's lazy items, driven through gpui's headless window.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use gpui_kit::{Context, IntoElement, ParentElement as _, Render, ScrollDelta, ScrollEvent, Styled as _, TestAppContext, VisualTestContext, Window, div, point, px};
use gpui_kit_winui::{ItemsLayout, ItemsView};

#[derive(Default)]
struct Many {
    built: Rc<RefCell<BTreeSet<usize>>>,
}

impl Render for Many {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let built = self.built.clone();
        div().w(px(400.)).h(px(400.)).child(
            ItemsView::new("many")
                .layout(ItemsLayout::UniformGrid { min_row_spacing: 0., min_column_spacing: 0., max_columns: None })
                .item_size(100., 100.)
                .lazy_items(1000, move |i, _, _| {
                    built.borrow_mut().insert(i);
                    div().size_full()
                })
                .size_full(),
        )
    }
}

fn frames(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn only_the_items_near_the_view_are_built(cx: &mut TestAppContext) {
    cx.update(gpui_kit_winui::init);
    let (view, cx) = cx.add_window_view(|_, _| Many::default());
    frames(cx);
    let built = view.read_with(cx, |v, _| v.built.clone());
    let first = built.take();
    assert!((0..16).all(|i| first.contains(&i)), "{first:?}");
    assert!(first.len() < 60, "{first:?}");

    cx.simulate_event(ScrollEvent { position: point(px(200.), px(200.)), delta: ScrollDelta::Pixels(point(px(0.), px(-5000.))), ..Default::default() });
    frames(cx);
    built.take();
    frames(cx);
    let then = built.take();
    // rows 50 to 53
    assert!((200..216).all(|i| then.contains(&i)), "{then:?}");
    assert!(then.len() < 60, "{then:?}");
}
