use gpui_kit::base::input::{InputEvent, InputState};
use gpui_kit::{AnyElement, AppContext as _, Context, Entity, ParentElement, SharedString, Styled, Subscription, Window, px};
use gpui_kit_winui::{Checkbox, PasswordBox, PasswordRevealMode};

use crate::{Gallery, output, sample};
use gpui_kit_winui::zoom::div;

/// State the page's samples keep between frames.
pub(crate) struct State {
    simple: Entity<InputState>,
    message: SharedString,
    custom: Entity<InputState>,
    reveal: Entity<InputState>,
    show_password: bool,
    _changed: Subscription,
}

impl State {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        let simple = cx.new(|cx| PasswordBox::state(window, cx));
        let changed = cx.subscribe_in(&simple, window, |g, input, event: &InputEvent, window, cx| {
            if !matches!(event, InputEvent::Change) {
                return;
            }
            let value = input.read(cx).value();
            if value.is_empty() || value == "Password" {
                g.password_box.message = "'Password' is not allowed.".into();
                input.update(cx, |s, cx| s.set_value("", window, cx));
            } else {
                g.password_box.message = SharedString::default();
            }
            cx.notify();
        });
        Self {
            simple,
            message: SharedString::default(),
            custom: cx.new(|cx| PasswordBox::state(window, cx).placeholder("Enter your password")),
            reveal: cx.new(|cx| PasswordBox::state(window, cx)),
            show_password: false,
            _changed: changed,
        }
    }
}

impl Gallery {
    pub(crate) fn password_box_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let state = &self.password_box;
        let simple = div()
            .flex()
            .flex_col()
            .items_start()
            .child(PasswordBox::new(&state.simple).w(px(300.)))
            .children((!state.message.is_empty()).then(|| output(state.message.to_string())));
        let custom = div()
            .flex()
            .flex_col()
            .items_start()
            .child(PasswordBox::new(&state.custom).header("Password").password_char('#').w(px(300.)));
        let shown = state.show_password;
        let mode = if shown { PasswordRevealMode::Visible } else { PasswordRevealMode::Hidden };
        let reveal = div()
            .flex()
            .items_center()
            .child(PasswordBox::new(&state.reveal).password_reveal_mode(mode).w(px(250.)).mr(px(8.)))
            .child(Checkbox::new("revealModeCheckBox").label("Show password").checked(shown).on_click(move |on, _, cx| {
                let on = *on;
                this.update(cx, |g, cx| {
                    g.password_box.show_password = on;
                    cx.notify();
                })
                .ok();
            }));
        vec![
            self.example("password-box-simple", sample(include_str!("../../samples/SimplePasswordbox.txt"), &[]), simple, None, None, cx),
            self.example(
                "password-box-custom",
                sample(include_str!("../../samples/PasswordboxHeaderPlaceholderText.txt"), &[]),
                custom,
                None,
                None,
                cx,
            ),
            self.example("password-box-reveal", sample(include_str!("../../samples/PasswordboxRevealMode.txt"), &[]), reveal, None, None, cx),
        ]
    }
}
