//! Popups and accelerators, driven through gpui's headless window.

use gpui_kit::{App, Context, IntoElement, ParentElement as _, Pixels, Point, Render, Styled as _, TestAppContext, VisualTestContext, Window, div, point, px};
use gpui_kit_winui::{AppBarButton, CommandBar, MenuBar, MenuBarItem, MenuFlyout, MenuFlyoutItem};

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
