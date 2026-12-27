//! Page navigation, connected animations and parallax, in gpui's headless window.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, Pixels, Render, ScrollHandle, Size, TestAppContext, VisualTestContext, Window, point, px};
use gpui_kit_winui::zoom::{div, whole};
use gpui_kit_winui::{
    ChildrenTransitions, ConnectedAnimation, ConnectedAnimationConfiguration, ConnectedAnimations, ConnectedElement, Frame, FrameState,
    NavigationTransition, ParallaxView, RepositionThemeTransition,
};

fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

struct Pages {
    frame: Entity<FrameState<u32>>,
    service: Entity<ConnectedAnimations>,
    flown: Rc<Cell<usize>>,
}

impl Render for Pages {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (service, flown) = (self.service.clone(), self.flown.clone());
        let frame = Frame::new("frame", &self.frame, move |page, _, _, _| {
            let flown = flown.clone();
            let look = move |_: Size<Pixels>, _: f32, _: &mut Window, _: &mut gpui_kit::App| {
                flown.set(flown.get() + 1);
                div().size_full()
            };
            let (id, width) = if *page == 1 { ("small", 50.) } else { ("large", 200.) };
            div().size_full().child(ConnectedElement::new(id, &service, look).w(px(width)).h(px(width)))
        });
        div().size_full().child(frame)
    }
}

#[gpui_kit::test]
fn an_element_flies_to_the_next_page_once(cx: &mut TestAppContext) {
    cx.update(gpui_kit_winui::init);
    let (flown, landed) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    let looks = flown.clone();
    let (view, cx) = cx.add_window_view(|_, cx| Pages {
        frame: cx.new(|_| FrameState::new(1)),
        service: cx.new(|_| ConnectedAnimations::new()),
        flown: looks,
    });
    draw(cx);
    let (frame, service) = view.read_with(cx, |v, _| (v.frame.clone(), v.service.clone()));
    assert_eq!(flown.get(), 0);
    let done = landed.clone();
    cx.update(|window, cx| {
        service.update(cx, |s, _| s.prepare("go", "small"));
        frame.update(cx, |f, cx| f.navigate(2, NavigationTransition::Suppress, cx));
        let animation =
            ConnectedAnimation::new(ConnectedAnimationConfiguration::Direct).on_completed(move |_, _| done.set(done.get() + 1));
        assert!(service.update(cx, |s, cx| s.start("go", "large", animation, window, cx)));
        // it was used up
        assert!(!service.update(cx, |s, cx| s.start("go", "large", ConnectedAnimation::default(), window, cx)));
    });
    draw(cx);
    assert!(flown.get() > 0);
    assert_eq!(landed.get(), 0);
    std::thread::sleep(Duration::from_millis(400));
    for _ in 0..3 {
        draw(cx);
    }
    assert_eq!(landed.get(), 1);
    let looks = flown.get();
    draw(cx);
    assert_eq!(flown.get(), looks);
    let back = cx.update(|_, cx| frame.update(cx, |f, cx| f.go_back(cx)));
    assert!(back && frame.read_with(cx, |f, _| *f.page() == 1 && !f.can_go_back()));
}

struct Zooming {
    frame: Entity<FrameState<u32>>,
    // the second page's part, each time it was laid out
    seen: Rc<RefCell<Vec<gpui_kit::Bounds<Pixels>>>>,
}

impl Render for Zooming {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let seen = self.seen.clone();
        let page = move |page: &u32, scale: f32, _: &mut Window, _: &mut gpui_kit::App| {
            assert_eq!(scale, 1.);
            let seen = seen.clone();
            let second = *page == 2;
            let probe = move |bounds, _: &mut Window, _: &mut gpui_kit::App| {
                if second {
                    seen.borrow_mut().push(bounds);
                }
            };
            div().size_full().p(px(20.)).child(whole(gpui_kit::canvas(probe, |_, _, _, _| {}).w(px(100.)).h(px(40.))))
        };
        div().w(px(400.)).h(px(400.)).child(Frame::new("frame", &self.frame, page))
    }
}

#[gpui_kit::test]
fn a_part_of_a_zooming_page_keeps_its_size(cx: &mut TestAppContext) {
    cx.update(gpui_kit_winui::init);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let parts = seen.clone();
    let (view, cx) = cx.add_window_view(|_, cx| Zooming { frame: cx.new(|_| FrameState::new(1)), seen: parts });
    draw(cx);
    let frame = view.read_with(cx, |v, _| v.frame.clone());
    cx.update(|_, cx| frame.update(cx, |f, cx| f.navigate(2, NavigationTransition::DrillIn, cx)));
    for _ in 0..19 {
        draw(cx);
        std::thread::sleep(Duration::from_millis(50));
    }
    draw(cx);
    let seen = seen.borrow();
    assert!(seen.iter().all(|b| b.size == gpui_kit::size(px(100.), px(40.))), "{seen:?}");
    // from nearer the middle to its place, never back
    assert!(seen[0].origin.x > px(25.), "{seen:?}");
    assert!(seen.windows(2).all(|w| w[1].origin.x <= w[0].origin.x && w[1].origin.y <= w[0].origin.y), "{seen:?}");
    assert_eq!(seen[seen.len() - 1].origin, point(px(20.), px(20.)));
}

struct Cards {
    frame: Entity<FrameState<u32>>,
    // the left edge of what is in the second page's card
    seen: Rc<RefCell<Vec<Pixels>>>,
}

const CARD: u32 = 0x123456;
const MOVED: u32 = 0x654321;

impl Render for Cards {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let seen = self.seen.clone();
        let page = move |page: &u32, _: f32, _: &mut Window, _: &mut gpui_kit::App| {
            let (seen, second) = (seen.clone(), *page == 2);
            let probe = move |bounds: gpui_kit::Bounds<Pixels>, _: &mut Window, _: &mut gpui_kit::App| {
                if second {
                    seen.borrow_mut().push(bounds.left());
                }
            };
            let inside = whole(gpui_kit::canvas(probe, |_, _, _, _| {}).size(px(40.)));
            let card = |color| div().h(px(60.)).p(px(10.)).rounded(px(8.)).border_1().bg(gpui_kit::rgb(color));
            div()
                .size_full()
                .when(second, |d| d.child(card(CARD).child(inside)).child(whole(card(MOVED))))
        };
        div().w(px(400.)).h(px(400.)).child(Frame::new("frame", &self.frame, page))
    }
}

#[gpui_kit::test]
fn a_card_of_a_zooming_page_grows_with_its_parts(cx: &mut TestAppContext) {
    cx.update(gpui_kit_winui::init);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let parts = seen.clone();
    let (view, cx) = cx.add_window_view(|_, cx| Cards { frame: cx.new(|_| FrameState::new(1)), seen: parts });
    draw(cx);
    let frame = view.read_with(cx, |v, _| v.frame.clone());
    let quads = |cx: &mut VisualTestContext, color: u32| {
        let color = gpui_kit::Hsla::from(gpui_kit::rgb(color));
        cx.update(|window, _| window.painted_quads().iter().any(|q| q.background.as_solid().is_some_and(|c| (c.h, c.s, c.l) == (color.h, color.s, color.l))))
    };
    cx.update(|_, cx| frame.update(cx, |f, cx| f.navigate(2, NavigationTransition::DrillIn, cx)));
    draw(cx);
    // they grow as paths, also in a part that moves in one piece
    assert_eq!((quads(cx, CARD), quads(cx, MOVED)), (false, false));
    std::thread::sleep(Duration::from_millis(900));
    draw(cx);
    draw(cx);
    assert_eq!((quads(cx, CARD), quads(cx, MOVED)), (true, true));
    let seen = seen.borrow();
    assert!(seen[0] > px(16.), "{seen:?}");
    assert_eq!(seen[seen.len() - 1], px(11.));
}

struct Parallax {
    source: ScrollHandle,
    top: Rc<Cell<f32>>,
}

impl Render for Parallax {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let top = self.top.clone();
        let behind = move |size: Size<Pixels>, _: &mut Window, _: &mut gpui_kit::App| {
            assert_eq!(size.height, px(300.));
            gpui_kit::canvas(move |bounds, _, _| top.set(bounds.origin.y.as_f32()), |_, _, _, _| {}).size_full()
        };
        div()
            .relative()
            .w(px(100.))
            .h(px(200.))
            .child(ParallaxView::new("parallax", behind).source(&self.source).vertical_shift(-100.))
            .child(
                div()
                    .id("list")
                    .absolute()
                    .inset_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.source)
                    .child(div().w_full().h(px(1200.))),
            )
    }
}

#[gpui_kit::test]
fn a_negative_shift_is_right_before_any_scrolling(cx: &mut TestAppContext) {
    cx.update(gpui_kit_winui::init);
    let top = Rc::new(Cell::new(0.));
    let seen = top.clone();
    let (view, cx) = cx.add_window_view(|_, _| Parallax { source: ScrollHandle::new(), top: seen });
    draw(cx);
    assert_eq!(top.get(), -100.);
    view.read_with(cx, |v, _| v.source.set_offset(point(px(0.), px(-1000.))));
    draw(cx);
    assert_eq!(top.get(), 0.);
}

struct Squares {
    middle: bool,
    right: Rc<Cell<f32>>,
}

impl Render for Squares {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let right = self.right.clone();
        let square = || div().size(px(50.));
        let mut panel = ChildrenTransitions::new("panel").flex().reposition(RepositionThemeTransition::default()).child("left", square());
        if self.middle {
            panel = panel.child("middle", square());
        }
        let probe = gpui_kit::canvas(move |bounds, _, _| right.set(bounds.origin.x.as_f32()), |_, _, _, _| {}).size_full();
        // it hugs its children
        div().flex().child(panel.child("right", square().child(probe)))
    }
}

#[gpui_kit::test]
fn children_glide_into_a_gap(cx: &mut TestAppContext) {
    cx.update(gpui_kit_winui::init);
    let right = Rc::new(Cell::new(0.));
    let seen = right.clone();
    let (view, cx) = cx.add_window_view(|_, _| Squares { middle: true, right: seen });
    draw(cx);
    assert_eq!(right.get(), 100.);
    view.update(cx, |v, cx| {
        v.middle = false;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(right.get() > 55., "{}", right.get());
    std::thread::sleep(Duration::from_millis(500));
    draw(cx);
    assert_eq!(right.get(), 50.);
}
