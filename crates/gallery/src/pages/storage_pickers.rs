//! WinUI Gallery's Storage pickers page.
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::base::input::{InputState, TextareaState};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FontWeight, Image, ImageFormat, IntoElement as _, ObjectFit, ParentElement as _,
    SharedString, Styled as _, StyledImage as _, Window, img, px,
};
use gpui_kit_winui::tokens::keys;
use gpui_kit_winui::{
    ActiveWinUiTheme as _, Button, CheckBox, ComboBox, FileOpenPicker, FileSavePicker, FolderPicker, InfoBar, NumberBox, NumberBoxState,
    PickedFile, PickerLocationId, RichTextBlock, Run, TextBox,
};

use crate::{Gallery, body, sample};
use gpui_kit_winui::zoom::{Div, div};

/// A browser's own picker has none of the dialog's options but the file types.
const WEB: bool = cfg!(target_family = "wasm");

const REOPENS: &str = "The picker reopens in the *last selected location*. The *SuggestedStartLocation* is only applied the *first time* the \
                       picker is opened (for example, right after app installation or when no previous selection exists).";
const BROWSER: &str = "In a browser, the page gets *the browser's own picker*: the file types apply, the other options don't. A saved file \
                       is a *download*.";

const FILE_TYPES: [(&str, &[&str]); 3] = [("All Files (*)", &["*"]), ("Text Files (*.txt)", &[".txt"]), ("Images (*.jpg, *.png)", &[".jpg", ".png"])];
const SAVE_TYPES: [(&str, &str, &str); 3] =
    [("Text Files (*.txt)", "Text Files", ".txt"), ("JSON Files (*.json)", "JSON Files", ".json"), ("XML Files (*.xml)", "XML Files", ".xml")];
const THUMBNAIL_MODES: [&str; 6] = ["PicturesView", "VideosView", "MusicView", "DocumentsView", "ListView", "SingleItem"];

/// The page's pickers, in order: which button is waiting for its dialog.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Picker {
    Single,
    Multiple,
    Save,
    Folder,
    Thumbnail,
    SuggestedFolder,
}

/// State the page's samples keep between frames.
pub(crate) struct State {
    open: Option<Picker>,
    // of the single, multiple, save and folder pickers
    commit: [Entity<InputState>; 4],
    location: [usize; 4],
    file_type: [usize; 2],
    single: SharedString,
    multiple: SharedString,
    content: Entity<TextareaState>,
    save_types: [bool; 3],
    extension: usize,
    file_name: Entity<InputState>,
    suggested_folder: Entity<InputState>,
    saved: SharedString,
    folder: SharedString,
    thumbnail_mode: usize,
    thumbnail_size: Entity<NumberBoxState>,
    thumbnail: Option<Arc<Image>>,
    thumbnail_details: SharedString,
}

impl State {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        let mut text = |value: &'static str, placeholder: &'static str| {
            cx.new(|cx| TextBox::state(window, cx).default_value(value).placeholder(placeholder))
        };
        let commit = [("Pick File", "Open"), ("Pick Files", "Open"), ("Save File", "Save"), ("Pick Folder", "Select Folder")]
            .map(|(value, placeholder)| text(value, placeholder));
        let (file_name, suggested_folder) = (text("NewDocument", ""), text("", "Optional"));
        Self {
            open: None,
            commit,
            location: [0; 4],
            file_type: [0; 2],
            single: "No file picked".into(),
            multiple: "No files picked".into(),
            content: cx.new(|cx| {
                let mut state = TextBox::textarea_state(window, cx);
                state.set_value("Hello, WinUI!", window, cx);
                state
            }),
            save_types: [false; 3],
            extension: 0,
            file_name,
            suggested_folder,
            saved: "No file saved".into(),
            folder: "No folder picked".into(),
            thumbnail_mode: 0,
            thumbnail_size: cx.new(|cx| NumberBoxState::new(window, cx).range(16., 1024.).with_value(200., window, cx)),
            thumbnail: None,
            thumbnail_details: "No file picked".into(),
        }
    }
}

/// Text with what is between asterisks in semibold.
pub(crate) fn marked(id: &'static str, text: &'static str) -> RichTextBlock {
    let runs = text.split('*').enumerate().map(|(i, text)| match i % 2 {
        0 => text.into(),
        _ => Run::new(text).font_weight(FontWeight::SEMIBOLD).into(),
    });
    RichTextBlock::new(id).selectable(false).paragraph(runs)
}

fn failed(error: io::Error) -> SharedString {
    format!("The picker couldn't be opened: {error}").into()
}

/// A file's name, and its picture for the thumbnail sample.
struct Thumbnail {
    picture: Option<Arc<Image>>,
    details: String,
}

/// The one Windows draws for the file, as in Explorer.
#[cfg(windows)]
async fn thumbnail(file: PickedFile, mode: usize, size: u32, _: &mut gpui_kit::AsyncApp) -> Thumbnail {
    use windows::Storage::FileProperties::{ThumbnailMode, ThumbnailOptions};
    use windows::Storage::{StorageFile, Streams::DataReader};
    use windows::core::HSTRING;

    let load = async {
        let stored = StorageFile::GetFileFromPathAsync(&HSTRING::from(file.path()))?.await?;
        let thumbnail = stored.GetThumbnailAsync(ThumbnailMode(mode as i32), size, ThumbnailOptions::UseCurrentScale)?.await?;
        let format = ImageFormat::from_mime_type(&thumbnail.ContentType()?.to_string()).unwrap_or(ImageFormat::Png);
        let reader = DataReader::CreateDataReader(&thumbnail)?;
        let mut bytes = vec![0; reader.LoadAsync(thumbnail.Size()? as u32)?.await? as usize];
        reader.ReadBytes(&mut bytes)?;
        windows::core::Result::Ok((Image::from_bytes(format, bytes), thumbnail.OriginalWidth()?, thumbnail.OriginalHeight()?))
    };
    let (name, mode) = (file.name(), THUMBNAIL_MODES[mode]);
    match load.await {
        Ok((picture, width, height)) => Thumbnail {
            picture: Some(Arc::new(picture)),
            details: format!("File: {name}\nMode: ThumbnailMode::{mode}\nRequested size: {size}\nReturned size: {width} x {height}"),
        },
        Err(error) => Thumbnail {
            picture: None,
            details: format!(
                "Could not retrieve a thumbnail for \"{name}\" using ThumbnailMode::{mode}.\nTry a different mode (for example, SingleItem) \
                 or a different file.\n({:08X})",
                error.code().0
            ),
        },
    }
}

/// Without Windows' thumbnails: a picture is its own.
#[cfg(not(windows))]
async fn thumbnail(file: PickedFile, _: usize, _: u32, cx: &mut gpui_kit::AsyncApp) -> Thumbnail {
    let name = file.name();
    let extension = file.path().extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let format = match extension.as_str() {
        "png" => Some(ImageFormat::Png),
        "jpg" | "jpeg" => Some(ImageFormat::Jpeg),
        "gif" => Some(ImageFormat::Gif),
        "webp" => Some(ImageFormat::Webp),
        "bmp" => Some(ImageFormat::Bmp),
        "svg" => Some(ImageFormat::Svg),
        _ => None,
    };
    let Some(format) = format else {
        return Thumbnail { picture: None, details: format!("File: {name}\nNo thumbnail available for the selected file.") };
    };
    let read = cx.update(|cx| file.read(cx));
    match read.await {
        Ok(bytes) => Thumbnail { picture: Some(Arc::new(Image::from_bytes(format, bytes))), details: format!("File: {name}") },
        Err(error) => Thumbnail { picture: None, details: format!("{name} couldn't be read: {error}") },
    }
}

impl Gallery {
    fn picker_done(&mut self, cx: &mut Context<Self>, set: impl FnOnce(&mut State)) {
        self.storage_pickers.open = None;
        set(&mut self.storage_pickers);
        cx.notify();
    }

    fn open_picker(&self, i: usize, cx: &App) -> FileOpenPicker {
        let state = &self.storage_pickers;
        let picker = FileOpenPicker::new()
            .commit_button_text(state.commit[i].read(cx).value())
            .suggested_start_location(PickerLocationId::ALL[state.location[i]]);
        FILE_TYPES[state.file_type[i]].1.iter().fold(picker, |picker, extension| picker.file_type(*extension))
    }

    fn pick_single_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.storage_pickers.open = Some(Picker::Single);
        let picked = self.open_picker(0, cx).pick_single_file(window, cx);
        cx.spawn(async move |this, cx| {
            let text = match picked.await {
                Ok(Some(file)) => format!("Picked: {}", file.path().display()).into(),
                Ok(None) => "No file selected.".into(),
                Err(error) => failed(error),
            };
            this.update(cx, |g, cx| g.picker_done(cx, |state| state.single = text)).ok();
        })
        .detach();
        cx.notify();
    }

    fn pick_multiple_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.storage_pickers.open = Some(Picker::Multiple);
        let picked = self.open_picker(1, cx).pick_multiple_files(window, cx);
        cx.spawn(async move |this, cx| {
            let text = match picked.await {
                Ok(files) if files.is_empty() => "No files selected.".into(),
                Ok(files) => {
                    let lines: Vec<_> = files.iter().map(|file| format!("- Picked: {}", file.path().display())).collect();
                    lines.join("\n").into()
                }
                Err(error) => failed(error),
            };
            this.update(cx, |g, cx| g.picker_done(cx, |state| state.multiple = text)).ok();
        })
        .detach();
        cx.notify();
    }

    fn pick_save_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.storage_pickers;
        state.open = Some(Picker::Save);
        let mut picker = FileSavePicker::new()
            .default_file_extension(SAVE_TYPES[state.extension].2)
            .suggested_file_name(state.file_name.read(cx).value())
            .commit_button_text(state.commit[2].read(cx).value())
            .suggested_start_location(PickerLocationId::ALL[state.location[2]])
            .suggested_folder(PathBuf::from(state.suggested_folder.read(cx).value().as_ref()));
        for ((_, name, extension), _) in SAVE_TYPES.iter().zip(state.save_types).filter(|(_, on)| *on) {
            picker = picker.file_type_choice(*name, [*extension]);
        }
        let content = state.content.read(cx).value().to_string();
        let picked = picker.pick_save_file(window, cx);
        cx.spawn(async move |this, cx| {
            let text = match picked.await {
                Ok(Some(file)) => {
                    let written = cx.update(|cx| file.write(content, cx));
                    match written.await {
                        Ok(()) if WEB => format!("Downloaded as: {}", file.name()).into(),
                        Ok(()) => format!("File saved to: {}", file.path().display()).into(),
                        Err(error) => format!("{} couldn't be saved: {error}", file.name()).into(),
                    }
                }
                Ok(None) => "File save canceled.".into(),
                Err(error) => failed(error),
            };
            this.update(cx, |g, cx| g.picker_done(cx, |state| state.saved = text)).ok();
        })
        .detach();
        cx.notify();
    }

    fn pick_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.storage_pickers;
        state.open = Some(Picker::Folder);
        let picked = FolderPicker::new()
            .commit_button_text(state.commit[3].read(cx).value())
            .suggested_start_location(PickerLocationId::ALL[state.location[3]])
            .pick_single_folder(window, cx);
        cx.spawn(async move |this, cx| {
            let text = match picked.await {
                Ok(Some(folder)) => format!("Picked: {}", folder.display()).into(),
                Ok(None) => "No folder selected.".into(),
                Err(error) => failed(error),
            };
            this.update(cx, |g, cx| g.picker_done(cx, |state| state.folder = text)).ok();
        })
        .detach();
        cx.notify();
    }

    fn pick_suggested_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.storage_pickers.open = Some(Picker::SuggestedFolder);
        let picked = FolderPicker::new().commit_button_text("Select folder").pick_single_folder(window, cx);
        cx.spawn_in(window, async move |this, cx| {
            let folder = picked.await.ok().flatten();
            this.update_in(cx, |g, window, cx| {
                if let Some(folder) = folder {
                    let text = folder.display().to_string();
                    g.storage_pickers.suggested_folder.update(cx, |state, cx| state.set_value(text, window, cx));
                }
                g.picker_done(cx, |_| {});
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn pick_thumbnail(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.storage_pickers;
        state.open = Some(Picker::Thumbnail);
        let size = state.thumbnail_size.read(cx).value();
        // a cleared box is NaN
        let size = if size.is_nan() { 200 } else { size as u32 };
        let mode = state.thumbnail_mode;
        let picked = FileOpenPicker::new().pick_single_file(window, cx);
        cx.spawn(async move |this, cx| {
            let result = match picked.await {
                Ok(Some(file)) => thumbnail(file, mode, size, cx).await,
                Ok(None) => Thumbnail { picture: None, details: "No file selected.".into() },
                Err(error) => Thumbnail { picture: None, details: failed(error).to_string() },
            };
            this.update(cx, |g, cx| {
                g.picker_done(cx, |state| {
                    state.thumbnail = result.picture;
                    state.thumbnail_details = result.details.into();
                })
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn picker_button(
        &self,
        picker: Picker,
        id: &'static str,
        label: &'static str,
        pick: fn(&mut Gallery, &mut Window, &mut Context<Gallery>),
        cx: &mut Context<Self>,
    ) -> Button {
        let this = cx.entity().downgrade();
        Button::new(id).label(label).disabled(self.storage_pickers.open == Some(picker)).on_click(move |_, window, cx| {
            this.update(cx, |g, cx| pick(g, window, cx)).ok();
        })
    }

    /// A combo box of an options pane that sets one of the state's indices.
    fn picker_combo(
        &self,
        id: impl Into<SharedString>,
        header: &'static str,
        items: Vec<SharedString>,
        selected: usize,
        set: impl Fn(&mut State, usize) + 'static,
        cx: &mut Context<Self>,
    ) -> ComboBox {
        let this = cx.entity().downgrade();
        ComboBox::new(id.into()).header(header).items(items).selected_index(Some(selected)).w(px(200.)).on_change(move |i, _, cx| {
            let i = *i;
            this.update(cx, |g, cx| {
                set(&mut g.storage_pickers, i);
                cx.notify();
            })
            .ok();
        })
    }

    fn picker_type(&self, i: usize, cx: &mut Context<Self>) -> ComboBox {
        let items = FILE_TYPES.map(|(name, _)| name.into()).to_vec();
        let selected = self.storage_pickers.file_type[i];
        self.picker_combo(format!("picker-type-{i}"), "File type", items, selected, move |state, to| state.file_type[i] = to, cx)
    }

    fn picker_commit(&self, i: usize) -> TextBox {
        TextBox::new(&self.storage_pickers.commit[i]).header("Commit button text").w(px(200.))
    }

    fn picker_location(&self, i: usize, cx: &mut Context<Self>) -> ComboBox {
        let items = PickerLocationId::ALL.map(|location| format!("{location:?}").into()).to_vec();
        let selected = self.storage_pickers.location[i];
        self.picker_combo(format!("picker-location-{i}"), "Suggested start location", items, selected, move |state, to| state.location[i] = to, cx)
    }

    pub(crate) fn storage_pickers_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let stack = || div().flex().flex_col().items_start().gap(px(8.));
        let page = || stack().flex_1().w_full().min_w_0();
        let result = |text: &SharedString| body(text.clone()).max_w_full();
        let commit = |i: usize| ("CommitButtonText", self.storage_pickers.commit[i].read(cx).value().to_string());
        let location = |i: usize| ("SuggestedStartLocation", format!("{:?}", PickerLocationId::ALL[self.storage_pickers.location[i]]));
        let types = |i: usize| {
            let lines = FILE_TYPES[self.storage_pickers.file_type[i]].1.iter().filter(|e| **e != "*");
            ("FileType", lines.map(|extension| format!("\n    .file_type(\"{extension}\")")).collect())
        };
        let single_code = sample(include_str!("../../samples/StoragePickersPickSingleFile.txt"), &[types(0), commit(0), location(0)]);
        let multiple_code = sample(include_str!("../../samples/StoragePickersPickMultipleFiles.txt"), &[types(1), commit(1), location(1)]);
        let folder_code = sample(include_str!("../../samples/StoragePickersPickFolder.txt"), &[commit(3), location(3)]);
        let state = &self.storage_pickers;
        let choices = SAVE_TYPES.iter().zip(state.save_types).filter(|(_, on)| *on);
        let choices = choices.map(|((_, name, extension), _)| format!("\n    .file_type_choice(\"{name}\", [\"{extension}\"])")).collect();
        let suggested = state.suggested_folder.read(cx).value();
        let suggested = if suggested.is_empty() { String::new() } else { format!("\n    .suggested_folder(r\"{suggested}\")") };
        let save_code = sample(
            include_str!("../../samples/StoragePickersSaveFile.txt"),
            &[
                ("FileTypes", choices),
                ("DefaultFileExtension", SAVE_TYPES[state.extension].2.into()),
                ("SuggestedFileName", state.file_name.read(cx).value().to_string()),
                ("SuggestedFolder", suggested),
                commit(2),
                location(2),
            ],
        );

        let note = InfoBar::new("picker-note")
            .child(div().my(px(12.)).mr(px(12.)).child(marked("picker-note-text", if WEB { BROWSER } else { REOPENS })))
            .closable(false);

        let single = page()
            .child(self.picker_button(Picker::Single, "picker-single", "Pick a single file", Self::pick_single_file, cx))
            .child(result(&state.single));
        let options = stack().child(self.picker_type(0, cx));
        let options = if WEB { options } else { options.child(self.picker_commit(0)).child(self.picker_location(0, cx)) };
        let single = self.example("picker-single", single_code, single, None, Some(options.into_any_element()), cx);

        let multiple = page()
            .child(self.picker_button(Picker::Multiple, "picker-multiple", "Pick multiple files", Self::pick_multiple_files, cx))
            .child(result(&state.multiple));
        let options = stack().child(self.picker_type(1, cx));
        let options = if WEB { options } else { options.child(self.picker_commit(1)).child(self.picker_location(1, cx)) };
        let multiple = self.example("picker-multiple", multiple_code, multiple, None, Some(options.into_any_element()), cx);

        let save = page()
            .child(TextBox::multi_line(&state.content).header("File content").w(px(500.)).max_w_full().h(px(200.)))
            .child(self.picker_button(Picker::Save, "picker-save", "Save a file", Self::pick_save_file, cx))
            .child(result(&state.saved));
        let options = self.save_options(stack(), cx);
        let save = self.example("picker-save", save_code, save, None, Some(options), cx);

        let folder = page()
            .child(self.picker_button(Picker::Folder, "picker-folder", "Pick a folder", Self::pick_folder, cx))
            .child(result(&state.folder));
        let options = (!WEB).then(|| stack().child(self.picker_commit(3)).child(self.picker_location(3, cx)).into_any_element());
        let folder = self.example("picker-folder", folder_code, folder, None, options, cx);

        let square = cx.winui().color(keys::SUBTLE_FILL_COLOR_TERTIARY_BRUSH);
        let thumbnail = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .child(
                stack()
                    .child(self.picker_button(Picker::Thumbnail, "picker-thumbnail", "Pick a file", Self::pick_thumbnail, cx))
                    .child(result(&state.thumbnail_details)),
            )
            .child(div().size(px(160.)).flex_none().overflow_hidden().rounded(px(4.)).bg(square).children(
                state.thumbnail.clone().map(|picture| img(picture).size_full().object_fit(ObjectFit::Contain)),
            ));
        let options = cfg!(windows).then(|| {
            let modes = THUMBNAIL_MODES.map(Into::into).to_vec();
            let mode = self.picker_combo("picker-thumbnail-mode", "Thumbnail mode", modes, state.thumbnail_mode, |state, i| state.thumbnail_mode = i, cx);
            let size = NumberBox::new("picker-thumbnail-size", &state.thumbnail_size).header("Requested size (px)").inline_spin_buttons();
            stack().child(mode).child(div().w(px(200.)).child(size)).into_any_element()
        });
        let code = sample(include_str!("../../samples/StoragePickersFileThumbnail.txt"), &[("Mode", THUMBNAIL_MODES[state.thumbnail_mode].into())]);
        let thumbnail = self.example("picker-thumbnail", code, thumbnail, None, options, cx);

        vec![div().mt(px(8.)).child(note).into_any_element(), single, multiple, save, folder, thumbnail]
    }

    fn save_options(&self, stack: Div, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.storage_pickers;
        let extensions = SAVE_TYPES.map(|(_, _, extension)| extension.into()).to_vec();
        let extension = self.picker_combo("picker-extension", "Default extension", extensions, state.extension, |state, i| state.extension = i, cx);
        let name = TextBox::new(&state.file_name).header("Suggested file name").w(px(200.));
        if WEB {
            return stack.child(extension).child(name).into_any_element();
        }
        let this = cx.entity().downgrade();
        let types = SAVE_TYPES.iter().enumerate().map(|(i, (label, ..))| {
            let this = this.clone();
            CheckBox::new(*label).label(*label).checked(state.save_types[i]).on_click(move |on, _, cx| {
                let on = *on;
                this.update(cx, |g, cx| {
                    g.storage_pickers.save_types[i] = on;
                    cx.notify();
                })
                .ok();
            })
        });
        let icon = div().font_family(cx.winui().symbol_font()).text_size(px(16.)).line_height(px(16.)).child("\u{f89a}");
        let select = self
            .picker_button(Picker::SuggestedFolder, "picker-suggested", "", Self::pick_suggested_folder, cx)
            .accessibility_label("Select folder")
            .tooltip("Select folder")
            .child(icon);
        stack
            .child(body("File types:"))
            .children(types)
            .child(extension)
            .child(name)
            .child(self.picker_commit(2))
            .child(self.picker_location(2, cx))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(px(8.))
                    .child(TextBox::new(&state.suggested_folder).header("Suggested folder").w(px(148.)))
                    .child(select),
            )
            .into_any_element()
    }
}
