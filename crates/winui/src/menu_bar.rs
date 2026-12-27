use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Bounds, DispatchPhase, ElementId, Entity, FocusHandle, InteractiveElement as _, IntoElement, MouseButton, MouseMoveEvent,
    ParentElement as _, Pixels, RenderOnce, SharedString, Styled as _, Window, canvas, px,
};

use crate::ActiveWinUiTheme as _;
use crate::MenuFlyout;
use crate::flyout::{self, FlyoutState, LINE};
use crate::templates::{CONTROL, Look, Template, styles};
use crate::tokens::keys;
use crate::visual::{VisualState, focus_rect, track_pointer};
use crate::zoom::div;

// lib.rs lists the menu types by name, so the split item goes out with this module's glob

// MenuBarItem's FocusVisualMargin -3
const FOCUS_MARGIN: f32 = 3.;

/// One title of a [`MenuBar`] and the menu it opens.
pub struct MenuBarItem {
    title: SharedString,
    flyout: MenuFlyout,
}

impl MenuBarItem {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            flyout: MenuFlyout::new(),
        }
    }

    pub fn flyout(mut self, flyout: MenuFlyout) -> Self {
        self.flyout = flyout;
        self
    }
}

/// A WinUI 3 `MenuBar`: a row of titles, each opening a [`MenuFlyout`] below it.
#[derive(IntoElement)]
pub struct MenuBar {
    id: ElementId,
    items: Vec<MenuBarItem>,
}

impl MenuBar {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            items: Vec::new(),
        }
    }

    pub fn item(mut self, item: MenuBarItem) -> Self {
        self.items.push(item);
        self
    }

    pub fn items(mut self, items: impl IntoIterator<Item = MenuBarItem>) -> Self {
        self.items.extend(items);
        self
    }
}

/// What opening a menu needs of each title.
struct Title {
    flyout: Entity<FlyoutState>,
    bounds: Entity<Bounds<Pixels>>,
    focus: FocusHandle,
}

fn any_open(titles: &[Title], cx: &App) -> bool {
    titles.iter().any(|t| flyout::is_open(&t.flyout, cx))
}

fn hide(titles: &[Title], cx: &mut App) {
    for title in titles {
        if flyout::is_open(&title.flyout, cx) {
            flyout::close(&title.flyout, cx);
        }
    }
}

/// Opens one title's menu under it, closing any other
/// (`MenuBarItem::ShowMenuFlyout`).
fn show(titles: &[Title], index: usize, window: &mut Window, cx: &mut App) {
    hide(titles, cx);
    let bounds = *titles[index].bounds.read(cx);
    flyout::open_under(&titles[index].flyout, bounds, window, cx);
}

impl RenderOnce for MenuBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let count = self.items.len();
        let child = |name: String| ElementId::NamedChild(Arc::new(self.id.clone()), name.into());
        let ids: Vec<ElementId> = (0..count).map(|i| child(format!("winui-menu-bar-item-{i}"))).collect();
        let titles: Vec<Title> = ids
            .iter()
            .enumerate()
            .map(|(i, id)| {
                let part = |name: &'static str| ElementId::NamedChild(Arc::new(id.clone()), name.into());
                let bounds = window.use_keyed_state(part("winui-bounds"), cx, |_, _| Bounds::default());
                let focus = window.use_keyed_state(part("winui-focus"), cx, |_, cx| cx.focus_handle());
                // TabNavigation="Once": one tab stop, the arrows move on from it
                let focus = focus.read(cx).clone().tab_stop(i == 0);
                Title {
                    flyout: flyout::state(id, window, cx),
                    bounds,
                    focus,
                }
            })
            .collect();
        let titles = Rc::new(titles);
        // the title under the pointer, to act only as it enters another
        let over = window.use_keyed_state(child("winui-menu-bar-over".into()), cx, |_, _| None::<usize>);

        // a menu closed from inside gives the focus back to its title
        for title in titles.iter() {
            if !flyout::is_open(&title.flyout, cx) && flyout::focus_handle(&title.flyout, cx).is_focused(window) {
                let focus = title.focus.clone();
                window.defer(cx, move |window, cx| focus.focus(window, cx));
            }
        }

        let theme = cx.winui();
        let background = theme.color(keys::MENU_BAR_BACKGROUND);
        let height = theme.number(keys::MENU_BAR_HEIGHT);
        let [pad_l, pad_t, pad_r, pad_b] = theme.edges(keys::MENU_BAR_ITEM_BUTTON_PADDING);
        let template = Template::get(styles::DEFAULT_MENU_BAR_ITEM_STYLE).expect("menu bar item template");

        let mut row = div().relative().flex().w_full().min_h(px(height)).bg(background);
        for (index, (item, id)) in self.items.into_iter().zip(ids).enumerate() {
            let title = &titles[index];
            let visual = VisualState::of(&id, window, cx);
            let open = flyout::is_open(&title.flyout, cx);
            // MenuBarItem::UpdateVisualStates
            let state = visual.read(cx);
            let common = if state.is_pressed() {
                "Pressed"
            } else if state.is_hovered() {
                "PointerOver"
            } else if open {
                "Selected"
            } else {
                "Normal"
            };
            let look = Look::new(template, &[common], None, cx);
            let [ml, mt, mr, mb] = look.edges(CONTROL, "Margin");
            let [bl, bt, br, bb] = flyout::device_border(look.edges("Background", "BorderThickness"), window);
            let radius = look.px(CONTROL, "CornerRadius");
            // the ContentButton inside follows the default button's foreground
            let foreground = match common {
                "Pressed" => cx.winui().color(keys::BUTTON_FOREGROUND_PRESSED),
                "PointerOver" => cx.winui().color(keys::BUTTON_FOREGROUND_POINTER_OVER),
                _ => look.color(CONTROL, "Foreground"),
            };
            let measure = {
                let bounds = title.bounds.clone();
                canvas(move |b, _, cx| bounds.update(cx, |old, _| *old = b), |_, _, _, _| {})
                    .absolute()
                    .inset_0()
            };
            let button = div()
                .id(id.clone())
                .track_focus(&title.focus)
                .relative()
                .flex()
                .items_center()
                .h(px(height) - mt - mb)
                .pl(pad_l)
                .pt(pad_t)
                .pr(pad_r)
                .pb(pad_b)
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(radius)
                        .bg(look.color("Background", "Background"))
                        .border_color(look.color("Background", "BorderBrush"))
                        .border_l(bl)
                        .border_t(bt)
                        .border_r(br)
                        .border_b(bb),
                )
                .child(
                    div()
                        .relative()
                        .whitespace_nowrap()
                        .text_size(px(14.))
                        .line_height(px(LINE))
                        .text_color(foreground)
                        .child(item.title),
                )
                .child(measure)
                .when(title.focus.is_focused(window) && window.last_input_was_keyboard(), |d| {
                    d.child(focus_rect([px(FOCUS_MARGIN); 4], radius, cx))
                })
                .on_mouse_down(MouseButton::Left, {
                    let titles = titles.clone();
                    move |_, window, cx| {
                        // the menu keeps the focus it is given here
                        window.prevent_default();
                        if flyout::is_open(&titles[index].flyout, cx) {
                            hide(&titles, cx);
                            titles[index].focus.focus(window, cx);
                        } else {
                            show(&titles, index, window, cx);
                        }
                    }
                });
            let button = track_pointer(button, &visual).into_any_element();
            let content = if flyout::is_visible(&title.flyout, cx) {
                flyout::context_host(button, &id, item.flyout.into(), title.flyout.clone(), window, cx)
            } else {
                button
            };
            let keyed = titles.clone();
            row = row.child(
                div()
                    .flex()
                    .flex_col()
                    .ml(ml)
                    .mt(mt)
                    .mr(mr)
                    .mb(mb)
                    .child(content)
                    .on_key_down(move |e, window, cx| {
                        if e.keystroke.modifiers.alt {
                            return;
                        }
                        let open = flyout::is_open(&keyed[index].flyout, cx);
                        match e.keystroke.key.as_str() {
                            // reaching here, an open menu had no submenu to open or close
                            key @ ("left" | "right") => {
                                let to = (index + if key == "left" { count - 1 } else { 1 }) % count;
                                keyed[to].focus.focus(window, cx);
                                if open {
                                    show(&keyed, to, window, cx);
                                }
                            }
                            "down" | "enter" | "space" if !open => show(&keyed, index, window, cx),
                            _ => return,
                        }
                        cx.stop_propagation();
                    }),
            );
        }

        // presses on the bar don't dismiss, and entering another title while a
        // menu is open moves the menu there
        let watch = canvas(
            {
                let titles = titles.clone();
                move |bounds, _, cx| {
                    for title in titles.iter() {
                        flyout::set_pass_through(&title.flyout, bounds, cx);
                    }
                }
            },
            move |_, _, window, _| {
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    let now = titles.iter().position(|t| t.bounds.read(cx).contains(&e.position));
                    if *over.read(cx) == now {
                        return;
                    }
                    over.update(cx, |over, _| *over = now);
                    if let Some(index) = now
                        && any_open(&titles, cx)
                        && !flyout::is_open(&titles[index].flyout, cx)
                    {
                        titles[index].focus.focus(window, cx);
                        show(&titles, index, window, cx);
                    }
                });
            },
        )
        .absolute()
        .inset_0();
        row.child(watch)
    }
}
