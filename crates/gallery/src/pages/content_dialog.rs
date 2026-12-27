use gpui_kit::{AnyElement, AppContext as _, Context, Entity, IntoElement as _, ParentElement as _, Styled as _, Window, px};
use gpui_kit_winui::{Button, CheckBox, ContentDialog, ContentDialogButton, ContentDialogClosed, ContentDialogResult, ContentDialogState};

use crate::{Gallery, body, sample};
use gpui_kit_winui::zoom::div;

/// State the page's samples keep between frames.
pub(crate) struct State {
    dialogs: [Entity<ContentDialogState>; 2],
    // each ShowAsync gets new content, so these are cleared on show
    upload: [bool; 2],
    results: [&'static str; 2],
}

impl State {
    pub(crate) fn new(_window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        let dialogs = [0, 1].map(|i| {
            let dialog = cx.new(ContentDialogState::new);
            cx.subscribe(&dialog, move |g: &mut Gallery, _, e: &ContentDialogClosed, cx| {
                g.content_dialog.results[i] = match (i, e.result) {
                    (0, ContentDialogResult::Primary) => "User saved their work",
                    (0, ContentDialogResult::Secondary) => "User did not save their work",
                    (_, ContentDialogResult::Primary) => "User replaced the file",
                    (_, ContentDialogResult::Secondary) => "User kept the file",
                    (_, ContentDialogResult::None) => "User cancelled the dialog",
                };
                cx.notify();
            })
            .detach();
            dialog
        });
        Self { dialogs, upload: [false; 2], results: [""; 2] }
    }
}

impl Gallery {
    pub(crate) fn content_dialog_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let sources = [include_str!("../../samples/ContentDialogBasic.txt"), include_str!("../../samples/ContentDialogWithoutDefault.txt")];
        [0, 1].map(|i| self.content_dialog_sample(i, sources[i], cx)).into()
    }

    fn content_dialog_sample(&mut self, i: usize, source: &str, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let state = self.content_dialog.dialogs[i].clone();
        let show = {
            let (this, state) = (this.clone(), state.clone());
            Button::new(["content-dialog-show", "content-dialog-show-no-default"][i])
                .label(["Show dialog", "Show dialog without a default action"][i])
                .on_click(move |_, window, cx| {
                    this.update(cx, |g, _| g.content_dialog.upload[i] = false).ok();
                    state.update(cx, |s, cx| s.show(window, cx));
                })
        };
        let upload = CheckBox::new(["content-dialog-upload", "content-dialog-upload-no-default"][i])
            .label("Upload your content to the cloud.")
            .checked(self.content_dialog.upload[i])
            .on_click(move |on, _, cx| {
                let on = *on;
                this.update(cx, |g, cx| {
                    g.content_dialog.upload[i] = on;
                    cx.notify();
                })
                .ok();
            });
        let (title, primary, secondary, default) = [
            ("Save your work?", "Save", "Don't Save", ContentDialogButton::Primary),
            ("Replace file?", "Replace", "Keep", ContentDialogButton::None),
        ][i];
        let dialog = ContentDialog::new(&state)
            .title(title)
            .primary_button_text(primary)
            .secondary_button_text(secondary)
            .close_button_text("Cancel")
            .default_button(default)
            .child(div().child("Lorem ipsum dolor sit amet, adipisicing elit."))
            .child(upload);
        // OutputTextBlockStyle: Margin 8,8,0,0
        let result = body(self.content_dialog.results[i]).ml(px(8.)).mt(px(8.));
        self.example(
            ["content-dialog-basic", "content-dialog-no-default"][i],
            sample(source, &[]),
            div().flex().items_start().child(show).child(result).child(dialog.into_any_element()),
            None,
            None,
            cx,
        )
    }
}
