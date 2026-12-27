use gpui_kit::{
    AnyElement, Context, IntoElement as _, ParentElement as _, SharedString, Styled as _, Subscription, WeakEntity, Window, px,
};
use gpui_kit_winui::{MenuBar, MenuBarItem, MenuFlyout, MenuFlyoutItem, MenuFlyoutSubItem, RadioMenuFlyoutItem};

use crate::{Gallery, body, sample};
use gpui_kit_winui::zoom::div;

/// State the page's samples keep between frames.
pub(crate) struct State {
    selected: [Option<SharedString>; 3],
    orientation: usize,
    size: usize,
    _accelerators: Subscription,
}

// the second sample's KeyboardAccelerators, all with Control
const ACCELERATORS: [(&str, &str); 9] = [
    ("n", "New"),
    ("o", "Open"),
    ("s", "Save"),
    ("e", "Exit"),
    ("z", "Undo"),
    ("x", "Cut"),
    ("c", "Copy"),
    ("v", "Paste"),
    ("i", "About"),
];

impl State {
    pub(crate) fn new(_window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        let accelerators = cx.observe_keystrokes(|g, e, _, cx| {
            let modifiers = e.keystroke.modifiers;
            if g.page != "MenuBar" || !modifiers.control || modifiers.alt || modifiers.shift || modifiers.platform {
                return;
            }
            if let Some((_, text)) = ACCELERATORS.iter().find(|(key, _)| *key == e.keystroke.key) {
                g.menu_bar.selected[1] = Some(clicked(text));
                cx.notify();
            }
        });
        Self {
            selected: Default::default(),
            orientation: 1,
            size: 1,
            _accelerators: accelerators,
        }
    }
}

fn clicked(text: &str) -> SharedString {
    format!("You clicked: {text}").into()
}

/// An item that reports itself under sample `n`.
fn item(this: &WeakEntity<Gallery>, n: usize, text: &'static str) -> MenuFlyoutItem {
    let this = this.clone();
    MenuFlyoutItem::new(text).on_click(move |_, cx| {
        this.update(cx, |g, cx| {
            g.menu_bar.selected[n] = Some(clicked(text));
            cx.notify();
        })
        .ok();
    })
}

fn radio(this: &WeakEntity<Gallery>, text: &'static str, checked: bool, set: impl Fn(&mut State) + 'static) -> RadioMenuFlyoutItem {
    let this = this.clone();
    RadioMenuFlyoutItem::new(text).checked(checked).on_click(move |_, cx| {
        this.update(cx, |g, cx| {
            set(&mut g.menu_bar);
            g.menu_bar.selected[2] = Some(clicked(text));
            cx.notify();
        })
        .ok();
    })
}

fn menu(title: &'static str, flyout: MenuFlyout) -> MenuBarItem {
    MenuBarItem::new(title).flyout(flyout)
}

impl Gallery {
    pub(crate) fn menu_bar_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let content = |selected: &Option<SharedString>, bar: MenuBar| {
            // an empty TextBlock still takes its line
            let text = body(selected.clone().unwrap_or_default()).h(px(19.)).line_height(px(19.));
            div().flex().flex_col().w_full().child(text).child(bar).into_any_element()
        };

        let simple = MenuBar::new("menu-bar-simple")
            .item(menu(
                "File",
                MenuFlyout::new().items(["New", "Open", "Save", "Exit"].map(|t| item(&this, 0, t))),
            ))
            .item(menu(
                "Edit",
                MenuFlyout::new().items(["Undo", "Cut", "Copy", "Paste"].map(|t| item(&this, 0, t))),
            ))
            .item(menu("Help", MenuFlyout::new().item(item(&this, 0, "About"))));
        let simple = self.example(
            "menu-bar-simple",
            sample(include_str!("../../samples/SimpleMenubar.txt"), &[]),
            content(&self.menu_bar.selected[0], simple),
            None,
            None,
            cx,
        );

        let keyed = |text: &'static str| {
            let key = ACCELERATORS
                .iter()
                .find(|(_, t)| *t == text)
                .map(|(key, _)| key.to_uppercase())
                .unwrap_or_default();
            item(&this, 1, text).accelerator_text(format!("Ctrl+{key}"))
        };
        let accelerators = MenuBar::new("menu-bar-accelerators")
            .item(menu("File", MenuFlyout::new().items(["New", "Open", "Save", "Exit"].map(keyed))))
            .item(menu("Edit", MenuFlyout::new().items(["Undo", "Cut", "Copy", "Paste"].map(keyed))))
            .item(menu("Help", MenuFlyout::new().item(keyed("About"))));
        let accelerators = self.example(
            "menu-bar-accelerators",
            sample(include_str!("../../samples/MenubarKeyboardAccelerators.txt"), &[]),
            content(&self.menu_bar.selected[1], accelerators),
            None,
            None,
            cx,
        );

        let (orientation, size) = (self.menu_bar.orientation, self.menu_bar.size);
        let new =
            MenuFlyoutSubItem::new("New").items(["Plain Text Document", "Rich Text Document", "Other Formats"].map(|t| item(&this, 2, t)));
        let view = MenuFlyout::new()
            .item(item(&this, 2, "Output"))
            .separator()
            .items(
                ["Landscape", "Portrait"]
                    .into_iter()
                    .enumerate()
                    .map(|(i, t)| radio(&this, t, i == orientation, move |s| s.orientation = i)),
            )
            .separator()
            .items(
                ["Small icons", "Medium icons", "Large icons"]
                    .into_iter()
                    .enumerate()
                    .map(|(i, t)| radio(&this, t, i == size, move |s| s.size = i)),
            );
        let rich = MenuBar::new("menu-bar-rich")
            .item(menu(
                "File",
                MenuFlyout::new()
                    .item(new)
                    .items(["Open", "Save"].map(|t| item(&this, 2, t)))
                    .separator()
                    .item(item(&this, 2, "Exit")),
            ))
            .item(menu(
                "Edit",
                MenuFlyout::new().items(["Undo", "Cut", "Copy", "Paste"].map(|t| item(&this, 2, t))),
            ))
            .item(menu("View", view))
            .item(menu("Help", MenuFlyout::new().item(item(&this, 2, "About"))));
        let rich = self.example(
            "menu-bar-rich",
            sample(include_str!("../../samples/MenubarSubmenusSeparatorsRadio.txt"), &[]),
            content(&self.menu_bar.selected[2], rich),
            None,
            None,
            cx,
        );
        vec![simple, accelerators, rich]
    }
}
