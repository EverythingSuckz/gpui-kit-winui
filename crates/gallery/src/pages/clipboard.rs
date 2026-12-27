//! WinUI Gallery's Clipboard page.
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::base::input::InputState;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, ClipboardEntry, ClipboardItem, ClipboardReadError, Context, Entity, Image,
    ObjectFit, ParentElement as _, SharedString, Styled as _, StyledImage as _, Task, Window, img, px,
};
use gpui_kit_winui::tokens::keys;
use gpui_kit_winui::{ActiveWinUiTheme as _, Button, RichEditBox, RichEditState, TextBox, ToggleSwitch};

use crate::pages::command_bar_flyout::rainier;
use crate::{Gallery, body, sample};
use gpui_kit_winui::zoom::{Div, div};

// tests click everything, and the clipboard is the developer's own
#[cfg(all(windows, not(test)))]
#[path = "clipboard/windows.rs"]
mod system;
#[cfg(target_family = "wasm")]
#[path = "clipboard/web.rs"]
mod system;
#[cfg(any(test, not(any(windows, target_family = "wasm"))))]
mod system {
    use futures_channel::mpsc::UnboundedReceiver;

    type Result<T> = std::result::Result<T, &'static str>;

    pub(super) const AVAILABLE: bool = false;
    const MISSING: &str = "gpui has no counterpart on this system";

    pub(super) async fn formats() -> Result<Vec<String>> {
        Err(MISSING)
    }

    pub(super) async fn clear() -> Result<()> {
        Err(MISSING)
    }

    pub(super) struct Monitor;

    pub(super) fn monitor() -> Result<(Monitor, UnboundedReceiver<()>)> {
        Err(MISSING)
    }
}

const WINDOWS_ONLY: &str = "This sample uses the Windows clipboard. Run the gallery on Windows to try it.";

/// State the page's samples keep between frames.
pub(crate) struct State {
    text: Entity<RichEditState>,
    copied: Option<Task<()>>,
    pasted: SharedString,
    picture: Option<Arc<Image>>,
    /// What it says, and whether that is good news.
    picture_status: Option<(SharedString, bool)>,
    files_status: SharedString,
    options_text: Entity<InputState>,
    in_history: bool,
    roaming: bool,
    options_status: SharedString,
    enabled: Option<Option<(bool, bool)>>,
    other_status: SharedString,
    monitor: Option<(system::Monitor, Task<()>)>,
}

impl State {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        let text = cx.new(|cx| {
            let mut state = RichEditState::new(cx);
            state.set_text("This text will be copied to the clipboard.", cx);
            state
        });
        let options_text = cx.new(|cx| {
            TextBox::state(window, cx).default_value("Text with clipboard options").placeholder("Enter text to copy with options")
        });
        Self {
            text,
            copied: None,
            pasted: "Click the button!".into(),
            picture: None,
            picture_status: None,
            files_status: "".into(),
            options_text,
            in_history: true,
            roaming: true,
            options_status: "".into(),
            enabled: None,
            other_status: "".into(),
            monitor: None,
        }
    }
}

fn unreadable(error: ClipboardReadError) -> SharedString {
    match error {
        ClipboardReadError::Denied(_) => "The browser didn't allow reading the clipboard.".into(),
        error => format!("The clipboard couldn't be read: {error}").into(),
    }
}

fn list(title: &str, formats: &[String]) -> SharedString {
    std::iter::once(title.to_string()).chain(formats.iter().map(|format| format!("  \u{2022} {format}"))).collect::<Vec<_>>().join("\n").into()
}

/// A TextBlock that keeps its line while empty.
fn status(text: &SharedString) -> Div {
    body(text.clone()).min_h(px(19.)).w_full()
}

fn column() -> Div {
    div().flex_1().w_full().min_w_0().flex().flex_col().items_start().gap(px(10.))
}

impl Gallery {
    fn copy_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let text = self.clipboard.text.read(cx).text();
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.clipboard.copied = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            this.update(cx, |g, cx| {
                g.clipboard.copied = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Reads the clipboard; `done` gets what is there.
    fn read_clipboard(
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut State, Result<Option<ClipboardItem>, ClipboardReadError>) + 'static,
    ) {
        let read = cx.read_from_clipboard_async();
        cx.spawn(async move |this, cx| {
            let item = read.await;
            this.update(cx, |g, cx| {
                done(&mut g.clipboard, item);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn paste_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        Self::read_clipboard(cx, |state, item| match item {
            Ok(item) => {
                if let Some(text) = item.and_then(|item| item.text()) {
                    state.pasted = text.into();
                }
            }
            Err(error) => state.pasted = unreadable(error),
        });
    }

    fn copy_image(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        #[cfg(target_family = "wasm")]
        cx.spawn(async move |this, cx| {
            let status = match system::write_image(&rainier()).await {
                Ok(()) => ("Image copied to clipboard.".into(), true),
                Err(error) => (format!("Error copying image to clipboard: {error}.").into(), false),
            };
            this.update(cx, |g, cx| {
                g.clipboard.picture_status = Some(status);
                cx.notify();
            })
            .ok();
        })
        .detach();
        #[cfg(not(target_family = "wasm"))]
        {
            cx.write_to_clipboard(ClipboardItem::new_image(&rainier()));
            self.clipboard.picture_status = Some(("Image copied to clipboard.".into(), true));
            cx.notify();
        }
    }

    fn paste_image(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        Self::read_clipboard(cx, |state, item| {
            let picture = item.map(|item| {
                item.and_then(|item| {
                    item.into_entries().find_map(|entry| if let ClipboardEntry::Image(image) = entry { Some(Arc::new(image)) } else { None })
                })
            });
            let status = match &picture {
                Ok(Some(_)) => "Image pasted from clipboard.".into(),
                Ok(None) | Err(ClipboardReadError::UnsupportedContent) => "Bitmap format is not available in the clipboard.".into(),
                Err(error) => unreadable(error.clone()),
            };
            state.picture_status = Some((status, matches!(picture, Ok(Some(_)))));
            state.picture = picture.ok().flatten();
        });
    }

    #[cfg(all(windows, not(test)))]
    fn copy_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = gpui_kit_winui::FileOpenPicker::new().pick_multiple_files(window, cx);
        cx.spawn(async move |this, cx| {
            let result = match picked.await {
                Ok(files) if files.is_empty() => return,
                Ok(files) => {
                    let paths: Vec<_> = files.iter().map(|file| file.path().to_owned()).collect();
                    let count = paths.len();
                    system::write_files(paths).await.map(|()| count).map_err(|e| e.message())
                }
                Err(error) => Err(error.to_string()),
            };
            let status = match result {
                Ok(count) => format!("{count} file(s) copied to clipboard."),
                Err(error) => format!("Error copying files to clipboard: {error}"),
            };
            this.update(cx, |g, cx| {
                g.clipboard.files_status = status.into();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    #[cfg(all(windows, not(test)))]
    fn paste_files(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        Self::read_clipboard(cx, |state, item| {
            let entries = item.ok().flatten().into_iter().flat_map(|item| item.into_entries());
            let files = entries.filter_map(|entry| if let ClipboardEntry::ExternalPaths(paths) = entry { Some(paths) } else { None }).next();
            state.files_status = match files {
                Some(files) => {
                    let names: Vec<_> =
                        files.paths().iter().map(|path| path.file_name().unwrap_or_default().to_string_lossy().into_owned()).collect();
                    let title = format!("Requested operation: {}\nFile(s) on clipboard ({}):", system::requested_operation(), names.len());
                    list(&title, &names)
                }
                None => "StorageItems format is not available in the clipboard.".into(),
            };
        });
    }

    #[cfg(all(windows, not(test)))]
    fn copy_with_options(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.clipboard;
        let text = state.options_text.read(cx).value();
        let allowed = |on: bool| if on { "allowed" } else { "excluded" };
        state.options_status = if text.is_empty() {
            "Please enter text to copy.".into()
        } else if let Ok(true) = system::write_text(&text, state.in_history, state.roaming) {
            format!("Text copied to clipboard. History: {}. Roaming: {}.", allowed(state.in_history), allowed(state.roaming)).into()
        } else {
            "Error copying content to clipboard.".into()
        };
        cx.notify();
    }

    #[cfg(any(test, not(windows)))]
    fn copy_files(&mut self, _: &mut Window, _: &mut Context<Self>) {}
    #[cfg(any(test, not(windows)))]
    fn paste_files(&mut self, _: &mut Window, _: &mut Context<Self>) {}
    #[cfg(any(test, not(windows)))]
    fn copy_with_options(&mut self, _: &mut Window, _: &mut Context<Self>) {}

    /// Lists the formats under `title`, or says `empty`.
    fn show_formats(title: &'static str, empty: &'static str, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            let status = match system::formats().await {
                Ok(formats) if formats.is_empty() => empty.into(),
                Ok(formats) => list(title, &formats),
                Err(error) => format!("The clipboard couldn't be read: {error}.").into(),
            };
            this.update(cx, |g, cx| {
                g.clipboard.other_status = status;
                cx.notify();
            })
            .ok();
        })
    }

    fn clear_clipboard(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let status = match system::clear().await {
                Ok(()) => "Clipboard has been cleared.".to_string(),
                Err(error) => format!("Error clearing clipboard: {error}."),
            };
            this.update(cx, |g, cx| {
                g.clipboard.other_status = status.into();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn monitor_clipboard(&mut self, on: bool, cx: &mut Context<Self>) {
        self.clipboard.monitor = None;
        let status = if !on {
            "Stopped monitoring clipboard changes.".to_string()
        } else {
            match system::monitor() {
                Ok((monitor, mut changes)) => {
                    let task = cx.spawn(async move |this, cx| {
                        while changes.recv().await.is_ok() {
                            let shown = this.update(cx, |_, cx| {
                                Self::show_formats("Clipboard content changed!\nNew formats:", "Clipboard content changed!\nClipboard is now empty.", cx)
                            });
                            let Ok(shown) = shown else { return };
                            shown.await;
                        }
                    });
                    self.clipboard.monitor = Some((monitor, task));
                    "Monitoring clipboard changes...".to_string()
                }
                Err(error) => format!("The clipboard can't be monitored: {error}."),
            }
        };
        self.clipboard.other_status = status.into();
        cx.notify();
    }

    pub(crate) fn clipboard_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        #[cfg(all(windows, not(test)))]
        self.clipboard.enabled.get_or_insert_with(system::enabled);
        let this = cx.entity().downgrade();
        let button = |id: &'static str, label: &'static str, run: fn(&mut Gallery, &mut Window, &mut Context<Gallery>)| {
            let this = this.clone();
            Button::new(id).label(label).on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                this.update(cx, |g, cx| run(g, window, cx)).ok();
            })
        };
        let toggle = |id: &'static str, header: &'static str, on: bool, set: fn(&mut Gallery, bool, &mut Context<Gallery>)| {
            let this = this.clone();
            ToggleSwitch::new(id).header(header).checked(on).on_click(move |on, _, cx| {
                let on = *on;
                this.update(cx, |g, cx| {
                    set(g, on, cx);
                    cx.notify();
                })
                .ok();
            })
        };
        let row = || div().flex().flex_wrap().gap(px(8.));
        let state = &self.clipboard;

        let copy = column()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .child(button("clipboard-copy-text", "Copy Text to the Clipboard", Self::copy_text))
                    .when(state.copied.is_some(), |d| d.child(body("Text copied to clipboard!").pl(px(20.)).pt(px(5.)))),
            )
            .child(RichEditBox::new(&state.text).w(px(800.)).max_w_full().h(px(100.)));
        let copy = self.example("clipboard-copy-text", sample(include_str!("../../samples/CopyTextClipboard.txt"), &[]), copy, None, None, cx);

        let paste = column()
            .gap_0()
            .child(button("clipboard-paste-text", "Paste Text from the Clipboard", Self::paste_text).mb(px(10.)))
            .child(body("Clipboard:").underline().pl(px(5.)).pt(px(5.)))
            .child(body(state.pasted.clone()).pl(px(5.)).pt(px(5.)).max_w_full());
        let paste = self.example("clipboard-paste-text", sample(include_str!("../../samples/PasteTextClipboard.txt"), &[]), paste, None, None, cx);

        // WinUI Gallery has failures in the success colour too
        let status_color = |good| {
            cx.winui().color(if good { keys::SYSTEM_FILL_COLOR_SUCCESS_BRUSH } else { keys::SYSTEM_FILL_COLOR_CAUTION_BRUSH })
        };
        let picture = |source: Arc<Image>| img(source).w(px(200.)).h(px(150.)).object_fit(ObjectFit::Cover);
        let image = column()
            .child(picture(rainier()))
            .child(
                row()
                    .child(button("clipboard-copy-image", "Copy Image to Clipboard", Self::copy_image))
                    .child(button("clipboard-paste-image", "Paste Image from Clipboard", Self::paste_image)),
            )
            .children(state.picture_status.clone().map(|(status, good)| body(status).text_color(status_color(good))))
            .children(state.picture.clone().map(picture));
        let image = self.example("clipboard-image", sample(include_str!("../../samples/ClipboardCopyPasteImage.txt"), &[]), image, None, None, cx);

        let files = column()
            .child(
                row()
                    .child(button("clipboard-copy-files", "Copy Files to Clipboard", Self::copy_files).disabled(!system::AVAILABLE))
                    .child(button("clipboard-paste-files", "Paste Files from Clipboard", Self::paste_files).disabled(!system::AVAILABLE)),
            )
            .child(if system::AVAILABLE { status(&state.files_status) } else { body(WINDOWS_ONLY) });
        let files = self.example("clipboard-files", sample(include_str!("../../samples/ClipboardCopyPasteFiles.txt"), &[]), files, None, None, cx);

        let said = |on: bool| if on { "enabled" } else { "disabled" };
        let options = column()
            .child(TextBox::new(&state.options_text).disabled(!system::AVAILABLE).w(px(400.)).max_w_full())
            .child(
                div()
                    .flex()
                    .gap(px(16.))
                    .child(toggle("clipboard-history", "Allow in History", state.in_history, |g, on, _| g.clipboard.in_history = on).disabled(!system::AVAILABLE))
                    .child(toggle("clipboard-roaming", "Allow Roaming", state.roaming, |g, on, _| g.clipboard.roaming = on).disabled(!system::AVAILABLE)),
            )
            .child(button("clipboard-copy-options", "Copy with Options", Self::copy_with_options).disabled(!system::AVAILABLE))
            .child(if system::AVAILABLE { status(&state.options_status) } else { body(WINDOWS_ONLY) })
            .children(state.enabled.flatten().map(|(history, roaming)| {
                div()
                    .flex()
                    .flex_wrap()
                    .gap_x(px(16.))
                    .child(body(format!("Clipboard history: {}", said(history))))
                    .child(body(format!("Clipboard roaming: {}", said(roaming))))
            }));
        let options =
            self.example("clipboard-options", sample(include_str!("../../samples/ClipboardHistoryRoamingOptions.txt"), &[]), options, None, None, cx);

        let formats = button("clipboard-formats", "Show Clipboard Formats", |_, _, cx| {
            Self::show_formats("Available formats on the clipboard:", "The clipboard is empty.", cx).detach()
        });
        let other = column()
            .child(row().child(formats).child(button("clipboard-clear", "Clear Clipboard", Self::clear_clipboard)))
            .child(toggle("clipboard-monitor", "Monitor ContentChanged", state.monitor.is_some(), Self::monitor_clipboard))
            .child(status(&state.other_status));
        let other = self.example("clipboard-other", sample(include_str!("../../samples/OtherClipboardOperations.txt"), &[]), other, None, None, cx);

        vec![copy, paste, image, files, options, other]
    }
}
