//! NavigationView's pane, driven through gpui's headless window.

use gpui_kit::{Context, IntoElement, ParentElement as _, Render, SharedString, Styled as _, TestAppContext, Window, div, point, px};
use gpui_kit_winui::{NavItem, NavigationView, PaneDisplayMode};

#[derive(Default)]
struct Pane {
    selected: Vec<SharedString>,
}

impl Render for Pane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity().downgrade();
        div().size_full().child(
            NavigationView::new("nav")
                .pane_display_mode(PaneDisplayMode::Left)
                .pane_toggle(false)
                .menu_items([NavItem::item("group", "Group").children([NavItem::item("child", "Child")])])
                .on_select(move |id, _, cx| {
                    let id = id.clone();
                    this.update(cx, |p, cx| {
                        p.selected.push(id);
                        cx.notify();
                    })
                    .ok();
                }),
        )
    }
}

#[gpui_kit::test]
fn the_arrow_folds_without_selecting(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit_winui::init(cx);
        cx.set_reduce_motion(true);
    });
    let (pane, cx) = cx.add_window_view(|_, _| Pane::default());
    let mut click = |x: f32, y: f32| {
        for _ in 0..2 {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
        }
        cx.simulate_click(point(px(x), px(y)), Default::default());
        pane.read_with(cx, |p, _| p.selected.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    };
    assert_eq!(click(295., 24.), Vec::<String>::new(), "the arrow only opens the group");
    assert_eq!(click(100., 64.), ["child"], "which is open now");
    assert_eq!(click(295., 24.), ["child"], "and closes it");
    assert_eq!(click(100., 64.), ["child"]);
    assert_eq!(click(100., 24.), ["child", "group"], "the row still selects");
}
