use gpui_kit::base::input::InputState;
use gpui_kit::{AnyElement, AppContext as _, Context, Entity, FontWeight, IntoElement as _, ParentElement as _, SharedString, Styled as _, Window, px};
use gpui_kit_winui::tokens::{Resource, keys};
use gpui_kit_winui::{DatePicker, PasswordBox, RadioButton, Resources, RichTextBlock, Run, TextBlock, TextBox, ThemeResources};

use crate::{Gallery, body, sample};
use gpui_kit_winui::zoom::div;

const CONTROLS: [&str; 10] =
    ["ListView", "TextBox", "PasswordBox", "AutoSuggestBox", "ComboBox", "DatePicker", "TimePicker", "TreeView", "NavigationView", "MenuBar"];

/// State the page's samples keep between frames.
pub(crate) struct State {
    compact: bool,
    names: [Entity<InputState>; 2],
    passwords: [Entity<InputState>; 2],
}

impl State {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        Self {
            compact: false,
            names: std::array::from_fn(|_| cx.new(|cx| TextBox::state(window, cx))),
            passwords: std::array::from_fn(|_| cx.new(|cx| PasswordBox::state(window, cx))),
        }
    }
}

impl Gallery {
    pub(crate) fn compact_sizing_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let State { compact, names, passwords } = &self.compact_sizing;
        let compact = *compact;

        let heading = Run::new("Controls that support compact styling:").font_weight(FontWeight::SEMIBOLD).into();
        let bullets = CONTROLS.into_iter().map(|name| format!("\n\u{2022} {name}").into());
        let list = RichTextBlock::new("compact-controls").mt(px(24.)).paragraph(std::iter::once(heading).chain(bullets));

        let form = div()
            .w(px(296.))
            .flex()
            .flex_col()
            .gap(px(if compact { 8. } else { 16. }))
            .child(TextBlock::new(if compact { "Compact Size" } else { "Standard Size" }).text_size(px(18.)))
            .child(TextBox::new(&names[0]).header("First Name:"))
            .child(TextBox::new(&names[1]).header("Last Name:"))
            .child(PasswordBox::new(&passwords[0]).header("Password:"))
            .child(PasswordBox::new(&passwords[1]).header("Confirm Password:"))
            .child(DatePicker::new("compact-date").header("Pick a date"));
        let resources = if compact {
            let header = Resource::Edges([0., 2., 0., 2.]);
            ThemeResources::compact().set(keys::TEXT_BOX_TOP_HEADER_MARGIN, header).set(keys::PASSWORD_BOX_TOP_HEADER_MARGIN, header)
        } else {
            ThemeResources::new()
        };

        let this = cx.entity().downgrade();
        let sizes = ["Standard", "Compact"].into_iter().enumerate().map(|(i, label)| {
            let this = this.clone();
            RadioButton::new(SharedString::from(format!("compact-{label}"))).label(label).checked(compact == (i == 1)).on_click(move |_, cx| {
                this.update(cx, |g, cx| {
                    g.compact_sizing.compact = i == 1;
                    cx.notify();
                })
                .ok();
            })
        });
        let options = div().flex().flex_col().gap(px(8.)).child(body("Fluent Standard and Compact Sizing")).children(sizes);
        let example = self.example(
            "compact-sizing",
            sample(include_str!("../../samples/CompactSizingControls.txt"), &[]),
            Resources::new(resources, form),
            None,
            Some(options.into_any_element()),
            cx,
        );
        vec![list.into_any_element(), example]
    }
}
