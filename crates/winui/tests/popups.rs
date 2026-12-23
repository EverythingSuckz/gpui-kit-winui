//! Popups and accelerators, driven through gpui's headless window.

use gpui_kit::{App, ClipboardItem, Context, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Pixels, Point, Render, Styled as _, TestAppContext, VisualTestContext, Window, canvas, div, point, px, size};
use gpui_kit_winui::{AppBarButton, CommandBar, MenuBar, MenuBarItem, MenuFlyout, MenuFlyoutItem, TeachingTip, TextBlock};

/// Popups are where they end up at once.
fn init(cx: &mut App) {
    gpui_kit_winui::init(cx);
    cx.set_reduce_motion(true);
}

/// A click, and the frames that place what it opened.
fn click(at: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_click(at, Default::default());
    for _ in 0..3 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
}

struct Bar {
    ran: usize,
    open: bool,
}

impl Render for Bar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let run = cx.entity().downgrade();
        let opened = run.clone();
        div().size_full().child(
            CommandBar::new("bar")
                .open(self.open)
                .on_open_change(move |open, _, cx| {
                    let open = *open;
                    opened.update(cx, |b, cx| {
                        b.open = open;
                        cx.notify();
                    })
                    .ok();
                })
                .secondary_command(AppBarButton::new("settings").label("Settings").keyboard_accelerator("ctrl-i").on_click(
                    move |_, _, cx| {
                        run.update(cx, |b, _| b.ran += 1).ok();
                    },
                )),
        )
    }
}

#[gpui_kit::test]
fn accelerators_take_any_key(cx: &mut TestAppContext) {
    cx.update(init);
    let (bar, cx) = cx.add_window_view(|_, _| Bar { ran: 0, open: false });
    cx.simulate_keystrokes("a shift-b f4");
    assert_eq!(bar.read_with(cx, |b, _| b.ran), 0);
    cx.simulate_keystrokes("ctrl-i");
    assert_eq!(bar.read_with(cx, |b, _| b.ran), 1);
}

#[gpui_kit::test]
fn a_command_bar_closes_when_its_window_loses_focus(cx: &mut TestAppContext) {
    cx.update(init);
    let (bar, cx) = cx.add_window_view(|_, _| Bar { ran: 0, open: true });
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    assert!(bar.read_with(cx, |b, _| b.open));
    cx.deactivate_window();
    assert!(!bar.read_with(cx, |b, _| b.open));
}

struct Menus {
    ran: usize,
    at_bottom: bool,
}

impl Render for Menus {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity().downgrade();
        let item = MenuFlyoutItem::new("New").on_click(move |_, cx| {
            this.update(cx, |m, _| m.ran += 1).ok();
        });
        let bar = MenuBar::new("menus").item(MenuBarItem::new("File").flyout(MenuFlyout::new().item(item)));
        let column = div().size_full().flex().flex_col();
        if self.at_bottom { column.justify_end() } else { column }.child(bar)
    }
}

const TITLE: Point<Pixels> = point(px(20.), px(20.));
const ITEM: Point<Pixels> = point(px(30.), px(60.));

#[gpui_kit::test]
fn a_menu_closes_when_its_window_loses_focus(cx: &mut TestAppContext) {
    cx.update(init);
    let (menus, cx) = cx.add_window_view(|_, _| Menus { ran: 0, at_bottom: false });
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    click(TITLE, cx);
    click(ITEM, cx);
    assert_eq!(menus.read_with(cx, |m, _| m.ran), 1, "the item is where the test clicks");

    click(TITLE, cx);
    cx.deactivate_window();
    click(ITEM, cx);
    assert_eq!(menus.read_with(cx, |m, _| m.ran), 1);
}

#[gpui_kit::test]
fn a_menu_without_room_below_opens_over_its_title(cx: &mut TestAppContext) {
    cx.update(init);
    let (menus, cx) = cx.add_window_view(|_, _| Menus { ran: 0, at_bottom: true });
    let bottom = cx.update(|window, _| window.viewport_size().height);
    click(point(TITLE.x, bottom - TITLE.y), cx);
    click(point(ITEM.x, bottom - ITEM.y), cx);
    assert_eq!(menus.read_with(cx, |m, _| m.ran), 1);
}

struct Text;

impl Render for Text {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(TextBlock::new("Some text to select").selectable(true).flex_1())
            .child(div().h(px(10.)).debug_selector(|| "below".into()))
    }
}

#[gpui_kit::test]
fn a_text_menu_leaves_the_layout_alone(cx: &mut TestAppContext) {
    cx.update(init);
    let (_, cx) = cx.add_window_view(|_, _| Text);
    let before = cx.debug_bounds("below").unwrap();
    let at = point(px(10.), px(8.));
    cx.simulate_event(gpui_kit::MouseDownEvent { button: MouseButton::Left, position: at, click_count: 2, ..Default::default() });
    cx.simulate_event(gpui_kit::MouseUpEvent { button: MouseButton::Left, position: at, click_count: 2, ..Default::default() });
    cx.simulate_mouse_down(at, MouseButton::Right, Default::default());
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("below").unwrap(), before);

    // and gives the focus back to the text
    cx.write_to_clipboard(ClipboardItem::new_string("nothing".into()));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-a ctrl-c");
    assert_eq!(cx.read_from_clipboard().and_then(|item| item.text()).as_deref(), Some("Some text to select"));
}

/// A tip whose target only moves the frame after the window's size changed, as beside a pane that measures itself.
struct Tip {
    width: Pixels,
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity().downgrade();
        let probe = canvas(
            move |_, window, cx| {
                let width = window.viewport_size().width;
                this.update(cx, |t, _| {
                    if t.width != width {
                        t.width = width;
                        window.request_animation_frame();
                    }
                })
                .ok();
            },
            |_, _, _, _| {},
        );
        div().size_full().child(probe.absolute()).child(
            div().absolute().left(self.width / 2.).top(px(300.)).child(
                TeachingTip::new("tip")
                    .title("Title")
                    .open(true)
                    .content(div().debug_selector(|| "content".into()).w(px(100.)).h(px(20.)))
                    .target(div().debug_selector(|| "target".into()).size(px(20.))),
            ),
        )
    }
}

fn beside_its_target(cx: &mut VisualTestContext) {
    for _ in 0..6 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    let (target, tip) = (cx.debug_bounds("target").unwrap(), cx.debug_bounds("content").unwrap());
    let gap = (target.top() - tip.bottom()).max(tip.top() - target.bottom());
    assert!(gap > px(0.) && gap < px(60.), "{target:?} {tip:?}");
    assert!((target.center().x - tip.center().x).abs() < px(200.), "{target:?} {tip:?}");
}

#[gpui_kit::test]
fn a_teaching_tip_open_from_the_start_finds_its_target(cx: &mut TestAppContext) {
    cx.update(init);
    let (_, cx) = cx.add_window_view(|_, _| Tip { width: px(0.) });
    beside_its_target(cx);
}

#[gpui_kit::test]
fn a_teaching_tip_follows_its_target_through_a_resize(cx: &mut TestAppContext) {
    cx.update(init);
    let (_, cx) = cx.add_window_view(|_, _| Tip { width: px(0.) });
    cx.simulate_resize(size(px(1900.), px(900.)));
    beside_its_target(cx);
    cx.simulate_resize(size(px(700.), px(900.)));
    beside_its_target(cx);
}
