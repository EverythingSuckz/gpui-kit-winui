//! Fingers on the controls, driven through gpui's headless window.

use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, ScrollHandle, Styled as _, TestAppContext, TouchEvent, TouchId,
    TouchPhase, VisualTestContext, Window, div, point, px,
};
use gpui_kit_winui::{
    AnnotatedScrollBar, FlipView, ListView, RefreshContainer, ScrollView, ScrollViewState, ScrollViewer, SwipeControl, SwipeItem, SwipeItems,
    SwipeMode,
};

struct Finger(u64);

impl Finger {
    fn send(&self, phase: TouchPhase, (x, y): (f32, f32), cx: &mut VisualTestContext) {
        cx.simulate_event(TouchEvent {
            id: TouchId(self.0),
            phase,
            position: point(px(x), px(y)),
            predicted_position: None,
            force: None,
        });
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }

    /// Down at `from` and along to `to`, still on the screen.
    fn drag(&self, from: (f32, f32), to: (f32, f32), cx: &mut VisualTestContext) {
        self.send(TouchPhase::Started, from, cx);
        for i in 1..=10 {
            let t = i as f32 / 10.;
            self.send(TouchPhase::Moved, (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t), cx);
        }
    }

    /// Lifts after a rest, so nothing is flung.
    fn lift(&self, at: (f32, f32), cx: &mut VisualTestContext) {
        std::thread::sleep(std::time::Duration::from_millis(120));
        self.send(TouchPhase::Ended, at, cx);
    }
}

fn y(handle: &ScrollHandle) -> f32 {
    -handle.offset().y.as_f32()
}

/// A page with a list in it, as the gallery's samples are.
#[derive(Default)]
struct Page {
    page: ScrollHandle,
    list: ScrollHandle,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let list = ListView::new("list").items((0..40).map(|i| format!("Row {i}"))).track_scroll(&self.list).w(px(200.)).h(px(200.));
        div().w(px(300.)).h(px(400.)).child(
            ScrollViewer::new("page")
                .track_scroll(&self.page)
                .size_full()
                .child(div().h(px(100.)).flex_none())
                .child(list)
                .child(div().h(px(1000.)).flex_none()),
        )
    }
}

#[gpui_kit::test]
fn a_pan_scrolls_the_list_or_the_page(cx: &mut TestAppContext) {
    cx.update(gpui_kit_winui::init);
    let (view, cx) = cx.add_window_view(|_, _| Page::default());
    let (page, list) = view.read_with(cx, |v, _| (v.page.clone(), v.list.clone()));
    let one = Finger(1);
    one.drag((100., 250.), (100., 150.), cx);
    one.lift((100., 150.), cx);
    assert_eq!((y(&list), y(&page)), (100., 0.), "a pan on the list is the list's");

    let two = Finger(2);
    two.drag((250., 350.), (250., 300.), cx);
    two.lift((250., 300.), cx);
    assert_eq!((y(&list), y(&page)), (100., 50.), "a pan beside it is the page's");
}

#[gpui_kit::test]
fn a_pan_stays_with_its_scroller(cx: &mut TestAppContext) {
    cx.update(gpui_kit_winui::init);
    let (view, cx) = cx.add_window_view(|_, _| Page::default());
    let (page, list) = view.read_with(cx, |v, _| (v.page.clone(), v.list.clone()));
    // the list is at its top: pulling it down is for the page, if anyone
    page.set_offset(point(px(0.), px(-50.)));
    list.set_offset(point(px(0.), px(-30.)));
    cx.update(|window, _| window.refresh());
    let one = Finger(1);
    one.drag((100., 100.), (100., 200.), cx);
    assert_eq!((y(&list), y(&page)), (0., 50.), "the list reaches its top and stops there");
    one.lift((100., 200.), cx);

    let two = Finger(2);
    two.drag((100., 100.), (100., 130.), cx);
    assert_eq!((y(&list), y(&page)), (0., 20.), "from its top the page takes over");
    // turning back under a list that moved along stays with the page
    for to in [120., 100., 80.] {
        two.send(TouchPhase::Moved, (100., to), cx);
    }
    assert_eq!((y(&list), y(&page)), (0., 70.));
}

#[derive(Default)]
struct Rows {
    page: ScrollHandle,
    invoked: usize,
}

impl Render for Rows {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity().downgrade();
        let archive = SwipeItem::new("Archive").on_invoked(move |_, cx| {
            this.update(cx, |v, _| v.invoked += 1).ok();
        });
        div().w(px(300.)).h(px(400.)).child(
            ScrollViewer::new("page")
                .track_scroll(&self.page)
                .size_full()
                .child(
                    SwipeControl::new("swipe")
                        .left_items(SwipeItems::new(SwipeMode::Reveal).item(archive))
                        .w(px(300.))
                        .h(px(60.))
                        .child(div().size_full()),
                )
                .child(div().h(px(1000.)).flex_none()),
        )
    }
}

#[gpui_kit::test]
fn a_finger_swipes_a_row_open(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit_winui::init(cx);
        cx.set_reduce_motion(true);
    });
    let (view, cx) = cx.add_window_view(|_, _| Rows::default());
    let page = view.read_with(cx, |v, _| v.page.clone());
    cx.update(|window, _| window.refresh());
    // up and down is the page's
    let one = Finger(1);
    one.drag((100., 50.), (100., 20.), cx);
    one.lift((100., 20.), cx);
    assert_eq!(y(&page), 30.);
    page.set_offset(point(px(0.), px(0.)));
    cx.update(|window, _| window.refresh());

    let two = Finger(2);
    two.drag((100., 30.), (200., 34.), cx);
    two.lift((200., 34.), cx);
    assert_eq!(y(&page), 0.);
    std::thread::sleep(std::time::Duration::from_millis(400));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    // a tap on the uncovered item runs it
    let three = Finger(3);
    three.send(TouchPhase::Started, (30., 30.), cx);
    three.send(TouchPhase::Ended, (30., 30.), cx);
    assert_eq!(view.read_with(cx, |v, _| v.invoked), 1);
}

#[gpui_kit::test]
fn one_tap_is_enough_after_a_quick_swipe(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit_winui::init(cx);
        cx.set_reduce_motion(true);
    });
    let (view, cx) = cx.add_window_view(|_, _| Rows::default());
    cx.update(|window, _| window.refresh());
    let one = Finger(1);
    one.drag((100., 30.), (240., 30.), cx);
    // flicked, not laid to rest
    one.send(TouchPhase::Ended, (240., 30.), cx);
    std::thread::sleep(std::time::Duration::from_millis(100));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let two = Finger(2);
    two.send(TouchPhase::Started, (30., 30.), cx);
    two.send(TouchPhase::Ended, (30., 30.), cx);
    assert_eq!(view.read_with(cx, |v, _| v.invoked), 1);
}

#[derive(Default)]
struct Pulled {
    page: ScrollHandle,
    list: ScrollHandle,
    refreshed: usize,
}

impl Render for Pulled {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity().downgrade();
        let list = ListView::new("list").items((0..40).map(|i| format!("Row {i}"))).track_scroll(&self.list).w(px(200.)).h(px(200.));
        div().w(px(300.)).h(px(400.)).child(
            ScrollViewer::new("page")
                .track_scroll(&self.page)
                .size_full()
                .child(
                    RefreshContainer::new("pull")
                        .track_scroll(&self.list)
                        .on_refresh_requested(move |_, _, cx| {
                            this.update(cx, |v, _| v.refreshed += 1).ok();
                        })
                        .w(px(200.))
                        .h(px(200.))
                        .child(list),
                )
                .child(div().h(px(1000.)).flex_none()),
        )
    }
}

#[gpui_kit::test]
fn a_finger_pulls_to_refresh(cx: &mut TestAppContext) {
    cx.update(gpui_kit_winui::init);
    let (view, cx) = cx.add_window_view(|_, _| Pulled::default());
    let (page, list) = view.read_with(cx, |v, _| (v.page.clone(), v.list.clone()));
    let one = Finger(1);
    one.drag((100., 150.), (100., 90.), cx);
    one.lift((100., 90.), cx);
    assert_eq!((y(&list), y(&page)), (60., 0.));
    let two = Finger(2);
    two.drag((100., 50.), (100., 160.), cx);
    two.lift((100., 160.), cx);
    assert_eq!(view.read_with(cx, |v, _| v.refreshed), 0, "the list wasn't at its top");
    let three = Finger(3);
    three.drag((100., 50.), (100., 90.), cx);
    three.lift((100., 90.), cx);
    assert_eq!(view.read_with(cx, |v, _| v.refreshed), 0, "not far enough");
    let four = Finger(4);
    four.drag((100., 50.), (100., 160.), cx);
    four.lift((100., 160.), cx);
    assert_eq!(view.read_with(cx, |v, _| v.refreshed), 1);
}

struct Rail {
    page: ScrollHandle,
    view: Entity<ScrollViewState>,
}

impl Render for Rail {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().w(px(300.)).h(px(400.)).child(
            ScrollViewer::new("page")
                .track_scroll(&self.page)
                .size_full()
                .child(
                    div()
                        .flex()
                        .h(px(300.))
                        .child(ScrollView::new("view").state(&self.view).w(px(200.)).h(px(300.)).child(div().h(px(3000.)).flex_none()))
                        .child(AnnotatedScrollBar::new("rail", &self.view).h(px(300.))),
                )
                .child(div().h(px(1000.)).flex_none()),
        )
    }
}

#[gpui_kit::test]
fn a_finger_drags_the_rail(cx: &mut TestAppContext) {
    cx.update(gpui_kit_winui::init);
    let (view, cx) = cx.add_window_view(|_, cx| Rail { page: ScrollHandle::new(), view: cx.new(|_| ScrollViewState::new()) });
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let page = view.read_with(cx, |v, _| v.page.clone());
    let one = Finger(1);
    one.drag((215., 60.), (215., 150.), cx);
    let halfway = view.read_with(cx, |v, cx| v.view.read(cx).offset().1);
    assert!((1200. ..1600.).contains(&halfway), "{halfway}");
    assert_eq!(y(&page), 0.);
    one.lift((215., 150.), cx);
    // and the view itself pans without the page
    let two = Finger(2);
    two.drag((100., 200.), (100., 150.), cx);
    assert_eq!(view.read_with(cx, |v, cx| v.view.read(cx).offset().1), halfway + 50.);
    assert_eq!(y(&page), 0.);
}

#[derive(Default)]
struct Flips {
    page: ScrollHandle,
    at: usize,
}

impl Render for Flips {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity().downgrade();
        let flip = FlipView::new("flip")
            .items((0..3).map(|_| div().size_full()))
            .on_selection_change(move |i, _, cx| {
                let i = *i;
                this.update(cx, |v, _| v.at = i).ok();
            })
            .w(px(300.))
            .h(px(200.));
        div().w(px(300.)).h(px(400.)).child(
            ScrollViewer::new("page").track_scroll(&self.page).size_full().child(flip).child(div().h(px(1000.)).flex_none()),
        )
    }
}

#[gpui_kit::test]
fn a_finger_flips_only_along_the_view(cx: &mut TestAppContext) {
    cx.update(gpui_kit_winui::init);
    let (view, cx) = cx.add_window_view(|_, _| Flips::default());
    let page = view.read_with(cx, |v, _| v.page.clone());
    let one = Finger(1);
    one.drag((150., 150.), (150., 50.), cx);
    one.lift((150., 50.), cx);
    assert_eq!((view.read_with(cx, |v, _| v.at), y(&page)), (0, 100.), "up and down is the page's");
    let two = Finger(2);
    two.drag((250., 50.), (50., 60.), cx);
    assert_eq!(view.read_with(cx, |v, _| v.at), 0, "it follows the finger until that lifts");
    two.lift((50., 60.), cx);
    assert_eq!((view.read_with(cx, |v, _| v.at), y(&page)), (1, 100.));
    let three = Finger(3);
    three.drag((150., 50.), (190., 50.), cx);
    three.lift((190., 50.), cx);
    assert_eq!(view.read_with(cx, |v, _| v.at), 1, "a short slow drag goes back");
}
