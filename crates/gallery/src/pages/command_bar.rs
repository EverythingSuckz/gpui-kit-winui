use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{AnyElement, App, Context, IntoElement as _, ParentElement as _, Styled as _, WeakEntity, Window, px};
use gpui_kit_winui::{ActiveWinUiTheme as _, AppBarButton, AppBarSeparator, Button, CommandBar, CommandBarDefaultLabelPosition};

use crate::{Gallery, body, sample};
use gpui_kit_winui::zoom::div;

#[derive(Default)]
pub(crate) struct State {
    open: bool,
    sticky: bool,
    multiple: bool,
    selected: Option<&'static str>,
}

impl State {
    pub(crate) fn new(_window: &mut Window, _cx: &mut Context<Gallery>) -> Self {
        Self::default()
    }
}

const ADDED: &str = r#"
        <AppBarButton Icon="Add" Label="Button 1">
            <AppBarButton.KeyboardAccelerators>
                <KeyboardAccelerator Modifiers="Control" Key="N" />
            </AppBarButton.KeyboardAccelerators>
        </AppBarButton>
        <AppBarButton Icon="Delete" Label="Button 2">
            <AppBarButton.KeyboardAccelerators>
                <KeyboardAccelerator Key="Delete" />
            </AppBarButton.KeyboardAccelerators>
        </AppBarButton>
        <AppBarSeparator />
        <AppBarButton Icon="FontDecrease" Label="Button 3">
            <AppBarButton.KeyboardAccelerators>
                <KeyboardAccelerator Modifiers="Control" Key="Subtract" />
            </AppBarButton.KeyboardAccelerators>
        </AppBarButton>
        <AppBarButton Icon="FontIncrease" Label="Button 4">
            <AppBarButton.KeyboardAccelerators>
                <KeyboardAccelerator Modifiers="Control" Key="Add" />
            </AppBarButton.KeyboardAccelerators>
        </AppBarButton>"#;

fn update(this: &WeakEntity<Gallery>, cx: &mut App, change: impl FnOnce(&mut State)) {
    this.update(cx, |g, cx| {
        change(&mut g.command_bar);
        cx.notify();
    })
    .ok();
}

impl Gallery {
    pub(crate) fn command_bar_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let &State {
            open,
            sticky,
            multiple,
            selected,
        } = &self.command_bar;

        // OnElementClicked
        let clicked = |id: &'static str, label: &'static str, icon: &'static str, keys: &str| {
            let this = this.clone();
            AppBarButton::new(id)
                .label(label)
                .icon(icon)
                .keyboard_accelerator(keys)
                .on_click(move |_, _, cx| update(&this, cx, |s| s.selected = Some(label)))
        };
        let added = |id: &'static str, label: &'static str, icon: &'static str, keys: &str| {
            AppBarButton::new(id).label(label).icon(icon).keyboard_accelerator(keys)
        };
        let changed = this.clone();
        let bar = CommandBar::new("PrimaryCommandBar")
            .default_label_position(CommandBarDefaultLabelPosition::Right)
            .open(open)
            .sticky(sticky)
            .on_open_change(move |open, _, cx| {
                let open = *open;
                update(&changed, cx, |s| s.open = open)
            })
            .primary_command(clicked("command-bar-add", "Add", "\u{e710}", "ctrl-a"))
            .primary_command(clicked("command-bar-edit", "Edit", "\u{e70f}", "ctrl-e"))
            .primary_command(clicked("command-bar-share", "Share", "\u{e72d}", "f4"))
            .secondary_command(clicked("command-bar-settings", "Settings", "\u{e713}", "ctrl-i"))
            .when(multiple, |bar| {
                bar.secondary_command(added("command-bar-1", "Button 1", "\u{e710}", "ctrl-n"))
                    .secondary_command(added("command-bar-2", "Button 2", "\u{e74d}", "delete"))
                    .secondary_command(AppBarSeparator::new())
                    .secondary_command(added("command-bar-3", "Button 3", "\u{e8e7}", "ctrl--"))
                    .secondary_command(added("command-bar-4", "Button 4", "\u{e8e8}", "ctrl-+"))
            });
        let example = div()
            .flex_1()
            .flex()
            .flex_col()
            .items_start()
            .child(div().w_full().flex().child(bar))
            .child(
                div()
                    .pt(px(8.))
                    .text_color(cx.winui().color(gpui_kit_winui::tokens::keys::TEXT_FILL_COLOR_PRIMARY_BRUSH))
                    .child(selected.map(|label| format!("You clicked: {label}")).unwrap_or_default()),
            );

        let option = |id: &'static str, label: &'static str, top: f32, change: fn(&mut State)| {
            let this = this.clone();
            div()
                .mt(px(top))
                .child(Button::new(id).child(label).on_click(move |_, _, cx| update(&this, cx, change)))
        };
        let options = div()
            .flex()
            .flex_col()
            .items_start()
            .child(body("Show or hide"))
            .child(option("command-bar-open", "Open command bar", 12., |s| {
                s.open = true;
                s.sticky = true;
            }))
            .child(option("command-bar-close", "Close command bar", 12., |s| {
                s.open = false;
                s.sticky = false;
            }))
            .child(body("Modify content").mt(px(16.)))
            .child(option("command-bar-add-secondary", "Add secondary commands", 12., |s| {
                s.multiple = true
            }))
            .child(option("command-bar-remove-secondary", "Remove secondary commands", 12., |s| {
                s.multiple = false
            }))
            .into_any_element();

        let code = sample(
            include_str!("../../samples/CommandBarLabelsSide.txt"),
            &[
                ("IsOpen", if open { "True" } else { "False" }.into()),
                ("IsSticky", if sticky { " IsSticky=\"True\" " } else { "" }.into()),
                ("MultipleButtonsSecondaryCommands", if multiple { ADDED } else { "" }.into()),
            ],
        );
        vec![self.example("command-bar-labels-side", code, example, None, Some(options), cx)]
    }
}
