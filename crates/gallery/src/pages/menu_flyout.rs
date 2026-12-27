use gpui_kit::{AnyElement, App, Context, ParentElement as _, SharedString, Styled as _, WeakEntity, Window, px};
use gpui_kit_winui::{
    AppBarButton, Button, MenuFlyout, MenuFlyoutItem, MenuFlyoutSubItem, RadioMenuFlyoutItem, SplitMenuFlyoutItem, ToggleMenuFlyoutItem,
};

use crate::{Gallery, body, sample};
use gpui_kit_winui::zoom::div;

/// State the page's samples keep between frames.
pub(crate) struct State {
    sort: Option<SharedString>,
    split: Option<SharedString>,
    repeat: bool,
    shuffle: bool,
    orientation: usize,
    size: usize,
}

impl State {
    pub(crate) fn new(_window: &mut Window, _cx: &mut Context<Gallery>) -> Self {
        // IsChecked="True" in the page's XAML
        Self {
            sort: None,
            split: None,
            repeat: true,
            shuffle: true,
            orientation: 1,
            size: 1,
        }
    }
}

fn update(this: &WeakEntity<Gallery>, cx: &mut App, f: impl FnOnce(&mut State)) {
    this.update(cx, |g, cx| {
        f(&mut g.menu_flyout);
        cx.notify();
    })
    .ok();
}

impl Gallery {
    pub(crate) fn menu_flyout_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let sort = AppBarButton::new("menu-flyout-sort")
            .icon("\u{e8cb}")
            .compact(true)
            .accessibility_label("Sort")
            .flyout(MenuFlyout::new().items(["rating", "match", "distance"].map(|by| {
                let this = this.clone();
                MenuFlyoutItem::new(format!("By {by}"))
                    .on_click(move |_, cx| update(&this, cx, |s| s.sort = Some(format!("Sort by: {by}").into())))
            })));
        let app_bar = self.example(
            "menu-flyout-app-bar",
            sample(include_str!("../../samples/AppbarbuttonMenuflyout.txt"), &[]),
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(sort)
                .children(self.menu_flyout.sort.clone().map(body)),
            None,
            None,
            cx,
        );

        let (repeat, shuffle) = (self.menu_flyout.repeat, self.menu_flyout.shuffle);
        let on = |on: bool| String::from(if on { "True" } else { "False" });
        let toggles = self.example(
            "menu-flyout-toggles",
            sample(
                include_str!("../../samples/MenuflyoutTogglemenuflyoutitemsMenuflyoutseparator.txt"),
                &[("RepeatToggle", on(repeat)), ("ShuffleToggle", on(shuffle))],
            ),
            Button::new("menu-flyout-toggle").label("Options").flyout(
                MenuFlyout::new()
                    .item(MenuFlyoutItem::new("Reset"))
                    .separator()
                    .item(ToggleMenuFlyoutItem::new("Repeat").checked(repeat).on_click({
                        let this = this.clone();
                        move |on, _, cx| update(&this, cx, |s| s.repeat = *on)
                    }))
                    .item(ToggleMenuFlyoutItem::new("Shuffle").checked(shuffle).on_click({
                        let this = this.clone();
                        move |on, _, cx| update(&this, cx, |s| s.shuffle = *on)
                    })),
            ),
            None,
            None,
            cx,
        );

        let cascading = self.example(
            "menu-flyout-cascading",
            sample(include_str!("../../samples/MenuflyoutCascadingMenus.txt"), &[]),
            Button::new("menu-flyout-file").label("File Options").flyout(
                MenuFlyout::new().item(MenuFlyoutItem::new("Open")).item(
                    MenuFlyoutSubItem::new("Send to")
                        .items(["Bluetooth", "Desktop (shortcut)"].map(MenuFlyoutItem::new))
                        .item(
                            MenuFlyoutSubItem::new("Compressed file")
                                .items(["Compress and email", "Compress to .7z", "Compress to .zip"].map(MenuFlyoutItem::new)),
                        ),
                ),
            ),
            None,
            None,
            cx,
        );

        let report = |text: &'static str| {
            let this = this.clone();
            move |_: &mut Window, cx: &mut App| update(&this, cx, |s| s.split = Some(format!("Clicked: {text}").into()))
        };
        let split_item = |text: &'static str, glyph: &'static str, choices: &'static [&'static str]| {
            SplitMenuFlyoutItem::new(text)
                .icon(glyph)
                .on_click(report(text))
                .items(choices.iter().map(|choice| MenuFlyoutItem::new(*choice).on_click(report(choice))))
        };
        let split = self.example(
            "menu-flyout-split",
            sample(include_str!("../../samples/MenuflyoutSplitmenuflyoutitems.txt"), &[]),
            div()
                .flex()
                .items_center()
                .child(
                    Button::new("menu-flyout-split-file").label("File Options").flyout(
                        MenuFlyout::new()
                            .item(split_item("Save", "\u{e74e}", &["Save as .docx", "Save as .pdf", "Save as .txt"]))
                            .item(split_item("Share", "\u{e72d}", &["Share via email", "Share via link"])),
                    ),
                )
                .children(self.menu_flyout.split.clone().map(body)),
            None,
            None,
            cx,
        );

        const EDIT: [(&str, &str, &str); 3] = [
            ("Share", "\u{e72d}", "Ctrl+S"),
            ("Copy", "\u{e8c8}", "Ctrl+C"),
            ("Delete", "\u{e74d}", "Delete"),
        ];
        let edit = |id: &'static str, keys: bool| {
            Button::new(id).label("Edit Options").flyout(
                MenuFlyout::new()
                    .items(EDIT.map(|(text, glyph, key)| {
                        let item = MenuFlyoutItem::new(text).icon(glyph);
                        if keys { item.accelerator_text(key) } else { item }
                    }))
                    .separator()
                    .items(["Rename", "Select"].map(MenuFlyoutItem::new)),
            )
        };
        let icons = self.example(
            "menu-flyout-icons",
            sample(include_str!("../../samples/MenuflyoutIcons.txt"), &[]),
            edit("menu-flyout-edit", false),
            None,
            None,
            cx,
        );
        let keys = self.example(
            "menu-flyout-keys",
            sample(include_str!("../../samples/MenuflyoutIconsKeyboardAccelerators.txt"), &[]),
            edit("menu-flyout-edit-keys", true),
            None,
            None,
            cx,
        );

        let (orientation, size) = (self.menu_flyout.orientation, self.menu_flyout.size);
        let radio = |texts: &'static [&'static str], checked: usize, set: fn(&mut State, usize)| {
            let this = this.clone();
            texts.iter().enumerate().map(move |(i, text)| {
                let this = this.clone();
                RadioMenuFlyoutItem::new(*text)
                    .checked(i == checked)
                    .on_click(move |_, cx| update(&this, cx, |s| set(s, i)))
            })
        };
        let radios = self.example(
            "menu-flyout-radios",
            sample(include_str!("../../samples/MenuflyoutRadiomenuflyoutitems.txt"), &[]),
            Button::new("menu-flyout-radio").label("Options").flyout(
                MenuFlyout::new()
                    .items(radio(&["Landscape", "Portrait"], orientation, |s, i| s.orientation = i))
                    .separator()
                    .items(radio(&["Small icons", "Medium icons", "Large icons"], size, |s, i| s.size = i)),
            ),
            None,
            None,
            cx,
        );
        vec![app_bar, toggles, cascading, split, icons, keys, radios]
    }
}
