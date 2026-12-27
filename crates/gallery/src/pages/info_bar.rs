use gpui_kit::{AnyElement, App, Context, IntoElement, ParentElement, Styled, WeakEntity, px};
use gpui_kit_winui::{Button, ButtonVariants as _, CheckBox, ComboBox, InfoBar, InfoBarSeverity};

use crate::{Gallery, sample};
use gpui_kit_winui::zoom::div;

const SEVERITIES: [&str; 4] = ["Informational", "Success", "Warning", "Error"];
const SEVERITY_VALUES: [InfoBarSeverity; 4] = [
    InfoBarSeverity::Informational,
    InfoBarSeverity::Success,
    InfoBarSeverity::Warning,
    InfoBarSeverity::Error,
];
const ESSENTIAL: &str = "Essential app message for your users to be informed of, acknowledge, or take action on.";
const SHORT_MESSAGE: &str = "A short essential app message.";
const LONG_MESSAGE: &str = "A long essential app message for your users to be informed of, acknowledge, or take action on. Lorem ipsum dolor sit amet, consectetur adipiscing elit. Proin dapibus dolor vitae justo rutrum, ut lobortis nibh mattis. Aenean id elit commodo, semper felis nec.";
const LINK: &str = "https://www.microsoft.com/";

/// State the page's samples keep between frames. `open` is per sample.
pub(crate) struct State {
    open: [bool; 3],
    severity: usize,
    short_message: bool,
    action: usize,
    icon_visible: bool,
    closable: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            open: [true; 3],
            severity: 0,
            short_message: false,
            action: 0,
            icon_visible: true,
            closable: true,
        }
    }
}

fn set(this: &WeakEntity<Gallery>, cx: &mut App, f: impl FnOnce(&mut State)) {
    this.update(cx, |g, cx| {
        f(&mut g.info_bar);
        cx.notify();
    })
    .ok();
}

fn flag(on: bool) -> String {
    if on { "True" } else { "False" }.into()
}

impl Gallery {
    pub(crate) fn info_bar_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let s = &self.info_bar;
        let (open, severity, short, action, icon, closable) = (s.open, s.severity, s.short_message, s.action, s.icon_visible, s.closable);

        let severity_sample = self.example(
            "info-bar-severity",
            sample(
                include_str!("../../samples/InfoBarSeverity.txt"),
                &[("IsOpen", flag(open[0])), ("Severity", SEVERITIES[severity].into())],
            ),
            InfoBar::new("info-bar-severity")
                .title("Title")
                .message(ESSENTIAL)
                .severity(SEVERITY_VALUES[severity])
                .open(open[0])
                .on_close({
                    let this = this.clone();
                    move |_, _, cx| set(&this, cx, |s| s.open[0] = false)
                }),
            None,
            Some(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .w(px(150.))
                    .child(CheckBox::new("info-bar-severity-open").label("Is Open").checked(open[0]).on_click({
                        let this = this.clone();
                        move |on: &bool, _, cx| {
                            let on = *on;
                            set(&this, cx, |s| s.open[0] = on)
                        }
                    }))
                    .child(
                        ComboBox::new("info-bar-severity-combo")
                            .header("Severity")
                            .items(SEVERITIES)
                            .selected_index(Some(severity))
                            .on_change({
                                let this = this.clone();
                                move |sel: &usize, _, cx| {
                                    let sel = *sel;
                                    set(&this, cx, |s| s.severity = sel)
                                }
                            }),
                    )
                    .into_any_element(),
            ),
            cx,
        );

        let display_message = if short { SHORT_MESSAGE } else { "A long essential app message..." };
        let display_button = match action {
            1 => "<InfoBar.ActionButton>\n    <Button Content=\"Action\" Click=\"InfoBarButton_Click\" />\n</InfoBar.ActionButton>",
            2 => {
                "<InfoBar.ActionButton>\n    <HyperlinkButton Content=\"Informational link\" NavigateUri=\"https://www.microsoft.com/\" />\n</InfoBar.ActionButton>"
            }
            _ => "",
        };
        let mut message_bar = InfoBar::new("info-bar-message")
            .title("Title")
            .message(if short { SHORT_MESSAGE } else { LONG_MESSAGE })
            .open(open[1])
            .on_close({
                let this = this.clone();
                move |_, _, cx| set(&this, cx, |s| s.open[1] = false)
            });
        match action {
            1 => message_bar = message_bar.action(Button::new("info-bar-action").label("Action")),
            2 => {
                message_bar = message_bar.action(
                    // InfoBarHyperlinkButtonMargin: the link starts 12px left of the text
                    div().ml(px(-12.)).child(
                        Button::new("info-bar-link")
                            .label("Informational link")
                            .hyperlink()
                            .navigate_uri(LINK),
                    ),
                )
            }
            _ => {}
        }
        let message_sample = self.example(
            "info-bar-message",
            sample(
                include_str!("../../samples/InfoBarMessageAction.txt"),
                &[
                    ("IsOpen", flag(open[1])),
                    ("DisplayMessage", display_message.into()),
                    ("DisplayButton", display_button.into()),
                ],
            ),
            message_bar,
            None,
            Some(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .w(px(150.))
                    .child(CheckBox::new("info-bar-message-open").label("Is Open").checked(open[1]).on_click({
                        let this = this.clone();
                        move |on: &bool, _, cx| {
                            let on = *on;
                            set(&this, cx, |s| s.open[1] = on)
                        }
                    }))
                    .child(
                        ComboBox::new("info-bar-message-length")
                            .header("Message Length")
                            .items(["Short", "Long"])
                            .selected_index(Some(if short { 0 } else { 1 }))
                            .on_change({
                                let this = this.clone();
                                move |sel: &usize, _, cx| {
                                    let short = *sel == 0;
                                    set(&this, cx, |s| s.short_message = short)
                                }
                            }),
                    )
                    .child(
                        ComboBox::new("info-bar-action-button")
                            .header("Action Button")
                            .items(["None", "Button", "Hyperlink"])
                            .selected_index(Some(action))
                            .on_change({
                                let this = this.clone();
                                move |sel: &usize, _, cx| {
                                    let sel = *sel;
                                    set(&this, cx, |s| s.action = sel)
                                }
                            }),
                    )
                    .into_any_element(),
            ),
            cx,
        );

        let icon_sample = self.example(
            "info-bar-icon-close",
            sample(
                include_str!("../../samples/InfoBarIconClose.txt"),
                &[
                    ("IsOpen", flag(open[2])),
                    ("IsIconVisible", flag(icon)),
                    ("IsClosable", flag(closable)),
                ],
            ),
            InfoBar::new("info-bar-icon-close")
                .title("Title")
                .message(ESSENTIAL)
                .open(open[2])
                .icon_visible(icon)
                .closable(closable)
                .on_close({
                    let this = this.clone();
                    move |_, _, cx| set(&this, cx, |s| s.open[2] = false)
                }),
            None,
            Some(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .w(px(150.))
                    .child(CheckBox::new("info-bar-icon-open").label("Is Open").checked(open[2]).on_click({
                        let this = this.clone();
                        move |on: &bool, _, cx| {
                            let on = *on;
                            set(&this, cx, |s| s.open[2] = on)
                        }
                    }))
                    .child(
                        CheckBox::new("info-bar-icon-visible")
                            .label("Is Icon Visible")
                            .checked(icon)
                            .on_click({
                                let this = this.clone();
                                move |on: &bool, _, cx| {
                                    let on = *on;
                                    set(&this, cx, |s| s.icon_visible = on)
                                }
                            }),
                    )
                    .child(
                        CheckBox::new("info-bar-icon-closable")
                            .label("Is Closable")
                            .checked(closable)
                            .on_click({
                                let this = this.clone();
                                move |on: &bool, _, cx| {
                                    let on = *on;
                                    set(&this, cx, |s| s.closable = on)
                                }
                            }),
                    )
                    .into_any_element(),
            ),
            cx,
        );

        vec![severity_sample, message_sample, icon_sample]
    }
}
