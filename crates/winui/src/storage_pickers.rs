//! WinUI's `FileOpenPicker`, `FileSavePicker` and `FolderPicker`: the system's
//! file dialogs with the options gpui's `prompt_for_paths` and
//! `prompt_for_new_path` leave out (file types, start location, button text).
//!
//! In a browser they are its own file input and download, and other systems get
//! gpui's prompts; both take only the options they have. WinUI's `ViewMode` is
//! left out: the Windows App SDK takes it but never uses it.

use std::io;
use std::path::{Path, PathBuf};

use gpui_kit::{App, SharedString, Task, Window};

/// `PickerLocationId`: where a picker opens until it has a last folder of its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PickerLocationId {
    #[default]
    DocumentsLibrary,
    ComputerFolder,
    Desktop,
    Downloads,
    MusicLibrary,
    PicturesLibrary,
    VideosLibrary,
    Objects3D,
    Unspecified,
}

impl PickerLocationId {
    pub const ALL: [Self; 9] = [
        Self::DocumentsLibrary,
        Self::ComputerFolder,
        Self::Desktop,
        Self::Downloads,
        Self::MusicLibrary,
        Self::PicturesLibrary,
        Self::VideosLibrary,
        Self::Objects3D,
        Self::Unspecified,
    ];
}

/// `PickFileResult`: a file the user picked.
#[derive(Clone, Debug)]
pub struct PickedFile {
    path: PathBuf,
    #[cfg(target_family = "wasm")]
    file: Option<web_sys::File>,
}

impl PickedFile {
    /// Its path; a browser tells only the name.
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn name(&self) -> String {
        self.path.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }

    #[cfg(not(target_family = "wasm"))]
    pub fn read(&self, cx: &App) -> Task<io::Result<Vec<u8>>> {
        let path = self.path.clone();
        cx.background_executor().spawn(async move { std::fs::read(path) })
    }

    /// Replaces its contents; in a browser, downloads them under its name.
    #[cfg(not(target_family = "wasm"))]
    pub fn write(&self, contents: impl Into<Vec<u8>>, cx: &App) -> Task<io::Result<()>> {
        let (path, contents) = (self.path.clone(), contents.into());
        cx.background_executor().spawn(async move { std::fs::write(path, contents) })
    }

    #[cfg(target_family = "wasm")]
    pub fn read(&self, cx: &App) -> Task<io::Result<Vec<u8>>> {
        let file = self.file.clone();
        cx.foreground_executor().spawn(async move {
            let Some(file) = file else { return Err(io::ErrorKind::NotFound.into()) };
            web::read(&file).await
        })
    }

    /// Replaces its contents; in a browser, downloads them under its name.
    #[cfg(target_family = "wasm")]
    pub fn write(&self, contents: impl Into<Vec<u8>>, _: &App) -> Task<io::Result<()>> {
        Task::ready(web::download(&self.name(), &contents.into()))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Kind {
    #[default]
    OpenOne,
    OpenMany,
    Folder,
    Save,
}

/// What the dialog's list of file types says, and the patterns behind it (`*.txt;*.md`).
type FileType = (String, String);

#[derive(Clone, Debug, Default)]
#[cfg_attr(not(windows), allow(dead_code))]
struct Request {
    kind: Kind,
    commit_button_text: SharedString,
    location: PickerLocationId,
    folder: Option<PathBuf>,
    file_types: Vec<FileType>,
    file_name: SharedString,
    default_extension: SharedString,
}

/// `.txt` as the dialog's `*.txt`.
fn pattern(extension: &str) -> String {
    if extension.starts_with('*') { extension.to_string() } else { format!("*{extension}") }
}

fn patterns(extensions: &[SharedString]) -> String {
    extensions.iter().map(|e| pattern(e)).collect::<Vec<_>>().join(";")
}

/// The open dialog's file types: all of the filter's together, then each.
fn open_types(filter: &[SharedString]) -> Vec<FileType> {
    let all = patterns(filter);
    match filter {
        [] => vec![("All files".into(), "*".into())],
        [only] if only == "*" => vec![("All files".into(), "*".into())],
        [_] => vec![(all.clone(), all)],
        _ => {
            let each = filter.iter().map(|e| (pattern(e), pattern(e)));
            std::iter::once((format!("Supported files ({all})"), all.clone())).chain(each).collect()
        }
    }
}

macro_rules! common {
    ($picker:ident) => {
        impl $picker {
            pub fn new() -> Self {
                Self::default()
            }

            /// What the dialog's accept button says.
            pub fn commit_button_text(mut self, text: impl Into<SharedString>) -> Self {
                self.request.commit_button_text = text.into();
                self
            }

            /// Where it opens the first time; Windows then reopens it where it was last used.
            pub fn suggested_start_location(mut self, location: PickerLocationId) -> Self {
                self.request.location = location;
                self
            }
        }
    };
}

/// Lets the user pick files to open.
///
/// ```ignore
/// let picked = FileOpenPicker::new().file_type(".jpg").file_type(".png").pick_single_file(window, cx);
/// cx.spawn(async move |_| {
///     if let Ok(Some(file)) = picked.await {
///         println!("{}", file.path().display());
///     }
/// })
/// .detach();
/// ```
#[derive(Clone, Debug, Default)]
pub struct FileOpenPicker {
    request: Request,
    filter: Vec<SharedString>,
}

common!(FileOpenPicker);

impl FileOpenPicker {
    /// Adds an extension (`.txt`) to `FileTypeFilter`; with none, or `*`, any file can be picked.
    pub fn file_type(mut self, extension: impl Into<SharedString>) -> Self {
        self.filter.push(extension.into());
        self
    }

    /// `PickSingleFileAsync`; None if the user cancelled.
    pub fn pick_single_file(self, window: &Window, cx: &mut App) -> Task<io::Result<Option<PickedFile>>> {
        let picked = self.pick(Kind::OpenOne, window, cx);
        cx.foreground_executor().spawn(async move { Ok(picked.await?.into_iter().next()) })
    }

    /// `PickMultipleFilesAsync`; empty if the user cancelled.
    pub fn pick_multiple_files(self, window: &Window, cx: &mut App) -> Task<io::Result<Vec<PickedFile>>> {
        self.pick(Kind::OpenMany, window, cx)
    }

    fn pick(self, kind: Kind, window: &Window, cx: &mut App) -> Task<io::Result<Vec<PickedFile>>> {
        show(Request { kind, file_types: open_types(&self.filter), ..self.request }, window, cx)
    }
}

/// Lets the user pick a folder.
#[derive(Clone, Debug, Default)]
pub struct FolderPicker {
    request: Request,
}

common!(FolderPicker);

impl FolderPicker {
    /// `PickSingleFolderAsync`; None if the user cancelled. A browser tells only the folder's name.
    pub fn pick_single_folder(self, window: &Window, cx: &mut App) -> Task<io::Result<Option<PathBuf>>> {
        let picked = show(Request { kind: Kind::Folder, ..self.request }, window, cx);
        cx.foreground_executor().spawn(async move { Ok(picked.await?.into_iter().next().map(|picked| picked.path)) })
    }
}

/// Lets the user pick where to save a file, for [`PickedFile::write`]. A browser
/// has no such dialog: there the file is a download with the suggested name.
#[derive(Clone, Debug, Default)]
pub struct FileSavePicker {
    request: Request,
}

common!(FileSavePicker);

impl FileSavePicker {
    /// Adds to `FileTypeChoices`: a name with its extensions (`"Text files", [".txt"]`).
    pub fn file_type_choice<T: Into<SharedString>>(
        mut self,
        name: impl Into<SharedString>,
        extensions: impl IntoIterator<Item = T>,
    ) -> Self {
        let extensions: Vec<SharedString> = extensions.into_iter().map(Into::into).collect();
        self.request.file_types.push((name.into().to_string(), patterns(&extensions)));
        self
    }

    /// The extension (`.txt`) a name typed without one gets.
    pub fn default_file_extension(mut self, extension: impl Into<SharedString>) -> Self {
        self.request.default_extension = extension.into();
        self
    }

    pub fn suggested_file_name(mut self, name: impl Into<SharedString>) -> Self {
        self.request.file_name = name.into();
        self
    }

    /// Opens there every time, over the start location and the last folder.
    pub fn suggested_folder(mut self, folder: impl Into<PathBuf>) -> Self {
        self.request.folder = Some(folder.into());
        self
    }

    /// `PickSaveFileAsync`; None if the user cancelled.
    pub fn pick_save_file(self, window: &Window, cx: &mut App) -> Task<io::Result<Option<PickedFile>>> {
        let mut request = self.request;
        request.kind = Kind::Save;
        if request.file_types.is_empty() {
            request.file_types = open_types(&[]);
        }
        let picked = show(request, window, cx);
        cx.foreground_executor().spawn(async move { Ok(picked.await?.into_iter().next()) })
    }
}

#[cfg(windows)]
fn show(request: Request, window: &Window, cx: &mut App) -> Task<io::Result<Vec<PickedFile>>> {
    let Some(owner) = crate::backdrop::hwnd(window) else { return prompt(request, cx) };
    let owner = owner.0 as isize;
    let (sender, receiver) = futures_channel::oneshot::channel();
    // the dialog runs its own message loop, and the owner has to keep answering
    let thread = std::thread::Builder::new().name("file-picker".into()).spawn(move || {
        sender.send(dialog::show(&request, owner)).ok();
    });
    cx.foreground_executor().spawn(async move {
        thread?;
        let paths = receiver.await.map_err(io::Error::other)??;
        Ok(paths.into_iter().map(|path| PickedFile { path }).collect())
    })
}

#[cfg(not(any(windows, target_family = "wasm")))]
fn show(request: Request, _: &Window, cx: &mut App) -> Task<io::Result<Vec<PickedFile>>> {
    prompt(request, cx)
}

/// gpui's own dialogs.
#[cfg(not(target_family = "wasm"))]
fn prompt(request: Request, cx: &mut App) -> Task<io::Result<Vec<PickedFile>>> {
    let text = Some(request.commit_button_text).filter(|text| !text.is_empty());
    if request.kind == Kind::Save {
        let folder = request.folder.or_else(std::env::home_dir).unwrap_or_default();
        let name = file_name(&request.file_name, &request.default_extension);
        let picked = cx.prompt_for_new_path(&folder, Some(&name));
        return cx.foreground_executor().spawn(async move {
            let path = picked.await.map_err(io::Error::other)?.map_err(io::Error::other)?;
            Ok(path.into_iter().map(|path| PickedFile { path }).collect())
        });
    }
    let picked = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
        files: request.kind != Kind::Folder,
        directories: request.kind == Kind::Folder,
        multiple: request.kind == Kind::OpenMany,
        prompt: text,
    });
    cx.foreground_executor().spawn(async move {
        let paths = picked.await.map_err(io::Error::other)?.map_err(io::Error::other)?;
        Ok(paths.unwrap_or_default().into_iter().map(|path| PickedFile { path }).collect())
    })
}

/// The suggested name with the default extension, unless it has one.
fn file_name(name: &str, extension: &str) -> String {
    let name = if name.is_empty() { "Untitled" } else { name };
    if Path::new(name).extension().is_some() { name.to_string() } else { format!("{name}{extension}") }
}

#[cfg(windows)]
mod dialog {
    use std::io;
    use std::path::PathBuf;

    use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
    };
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        FOLDERID_ComputerFolder, FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Objects3D,
        FOLDERID_Pictures, FOLDERID_Videos, FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog,
        FileSaveDialog, IFileDialog, IFileOpenDialog, IFileSaveDialog, IShellItem, KF_FLAG_DEFAULT, SHCreateItemFromParsingName,
        SHGetKnownFolderItem, SIGDN_FILESYSPATH,
    };
    use windows::core::{HRESULT, HSTRING, Interface as _, PCWSTR, Result};

    use super::{Kind, PickerLocationId, Request};

    struct Apartment;

    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: pairs with the CoInitializeEx in `show`, on the same thread
            unsafe { CoUninitialize() };
        }
    }

    pub(super) fn show(request: &Request, owner: isize) -> io::Result<Vec<PathBuf>> {
        // SAFETY: this thread is the dialog's own
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
        let _apartment = Apartment;
        match run(request, HWND(owner as *mut _)) {
            Err(error) if error.code() == HRESULT::from_win32(ERROR_CANCELLED.0) => Ok(Vec::new()),
            result => Ok(result?),
        }
    }

    fn location(location: PickerLocationId) -> Option<IShellItem> {
        let id = match location {
            PickerLocationId::DocumentsLibrary => FOLDERID_Documents,
            PickerLocationId::ComputerFolder => FOLDERID_ComputerFolder,
            PickerLocationId::Desktop => FOLDERID_Desktop,
            PickerLocationId::Downloads => FOLDERID_Downloads,
            PickerLocationId::MusicLibrary => FOLDERID_Music,
            PickerLocationId::PicturesLibrary => FOLDERID_Pictures,
            PickerLocationId::VideosLibrary => FOLDERID_Videos,
            PickerLocationId::Objects3D => FOLDERID_Objects3D,
            PickerLocationId::Unspecified => return None,
        };
        // SAFETY: a constant id; Windows 11 may not have the 3D Objects folder
        unsafe { SHGetKnownFolderItem(&id, KF_FLAG_DEFAULT, None).ok() }
    }

    fn path(item: &IShellItem) -> Result<PathBuf> {
        // SAFETY: the string is ours to free once copied
        unsafe {
            let name = item.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = PathBuf::from(name.to_hstring().to_os_string());
            CoTaskMemFree(Some(name.0 as *const _));
            Ok(path)
        }
    }

    /// The dialog with everything the request asks for, not yet shown.
    fn dialog(request: &Request) -> Result<IFileDialog> {
        let save = request.kind == Kind::Save;
        // SAFETY: COM is up on this thread, and every string outlives the call it is passed to
        unsafe {
            let dialog: IFileDialog = if save {
                CoCreateInstance::<_, IFileSaveDialog>(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?.cast()?
            } else {
                CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?.cast()?
            };
            let mut options = dialog.GetOptions()? | FOS_FORCEFILESYSTEM;
            match request.kind {
                Kind::OpenOne => options |= FOS_FILEMUSTEXIST,
                Kind::OpenMany => options |= FOS_FILEMUSTEXIST | FOS_ALLOWMULTISELECT,
                Kind::Folder => options |= FOS_PICKFOLDERS,
                Kind::Save => {}
            }
            dialog.SetOptions(options)?;
            if !request.commit_button_text.is_empty() {
                dialog.SetOkButtonLabel(&HSTRING::from(request.commit_button_text.as_ref()))?;
            }
            if let Some(folder) = location(request.location) {
                dialog.SetDefaultFolder(&folder)?;
            }
            let folder = request.folder.as_ref().filter(|folder| !folder.as_os_str().is_empty());
            // one that is gone is only a suggestion lost
            if let Some(folder) = folder.and_then(|f| SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(f.as_path()), None).ok()) {
                dialog.SetFolder(&folder)?;
            }
            let types: Vec<_> = request.file_types.iter().map(|(name, spec)| (HSTRING::from(name), HSTRING::from(spec))).collect();
            let types: Vec<_> = types
                .iter()
                .map(|(name, spec)| COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(spec.as_ptr()) })
                .collect();
            if request.kind != Kind::Folder {
                dialog.SetFileTypes(&types)?;
            }
            if save {
                dialog.SetFileName(&HSTRING::from(request.file_name.as_ref()))?;
                dialog.SetDefaultExtension(&HSTRING::from(request.default_extension.trim_start_matches('.')))?;
            }
            Ok(dialog)
        }
    }

    fn run(request: &Request, owner: HWND) -> Result<Vec<PathBuf>> {
        let dialog = dialog(request)?;
        // SAFETY: COM is up on this thread, and the owner is a window of this app
        unsafe {
            dialog.Show(Some(owner))?;
            if request.kind == Kind::Save {
                return Ok(vec![path(&dialog.GetResult()?)?]);
            }
            let items = dialog.cast::<IFileOpenDialog>()?.GetResults()?;
            (0..items.GetCount()?).map(|i| path(&items.GetItemAt(i)?)).collect()
        }
    }

    #[cfg(test)]
    mod tests {
        use super::super::open_types;
        use super::*;

        #[test]
        fn windows_takes_every_option() {
            // SAFETY: a test's own thread, which ends with it
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() };
            let _apartment = Apartment;
            for kind in [Kind::OpenOne, Kind::OpenMany, Kind::Folder, Kind::Save] {
                for location in PickerLocationId::ALL {
                    let request = Request {
                        kind,
                        commit_button_text: "Pick".into(),
                        location,
                        folder: Some(std::env::temp_dir()),
                        file_types: open_types(&[".jpg".into(), ".png".into()]),
                        file_name: "NewDocument".into(),
                        default_extension: ".txt".into(),
                    };
                    let dialog = dialog(&request).unwrap();
                    // SAFETY: COM is up on this thread
                    let folder = unsafe { path(&dialog.GetFolder().unwrap()).unwrap() };
                    assert_eq!(folder.canonicalize().unwrap(), std::env::temp_dir().canonicalize().unwrap());
                }
            }
            for location in PickerLocationId::ALL {
                // Windows 11 has no 3D Objects folder
                let missing = matches!(location, PickerLocationId::Unspecified | PickerLocationId::Objects3D);
                assert!(self::location(location).is_some() || missing, "{location:?}");
            }
        }
    }
}

#[cfg(target_family = "wasm")]
fn show(request: Request, _: &Window, cx: &mut App) -> Task<io::Result<Vec<PickedFile>>> {
    if request.kind == Kind::Save {
        let path = file_name(&request.file_name, &request.default_extension).into();
        return Task::ready(Ok(vec![PickedFile { path, file: None }]));
    }
    // now, while the browser still counts it as the user's click
    let picked = web::pick(&request);
    let folder = request.kind == Kind::Folder;
    cx.foreground_executor().spawn(async move {
        let files = picked?.await.map_err(io::Error::other)?;
        let named = files.into_iter().map(|file| {
            // "folder/inner/file.txt" when a folder was picked
            let path = if folder { web::relative_path(&file) } else { file.name() };
            let path = if folder { path.split('/').next().unwrap_or_default().to_string() } else { path };
            PickedFile { path: path.into(), file: (!folder).then_some(file) }
        });
        Ok(named.collect())
    })
}

#[cfg(target_family = "wasm")]
mod web {
    use std::cell::RefCell;
    use std::io;
    use std::rc::Rc;

    use futures_channel::oneshot;
    use wasm_bindgen::{JsCast as _, JsValue, closure::Closure};
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{Blob, File, HtmlAnchorElement, HtmlInputElement, Url};

    use super::{Kind, Request};

    fn error(value: JsValue) -> io::Error {
        io::Error::other(value.as_string().unwrap_or_else(|| format!("{value:?}")))
    }

    fn element<T: wasm_bindgen::JsCast>(name: &str) -> io::Result<T> {
        let document = web_sys::window().and_then(|w| w.document()).ok_or(io::ErrorKind::Unsupported)?;
        let element = document.create_element(name).map_err(error)?;
        element.dyn_into().map_err(|_| io::ErrorKind::Unsupported.into())
    }

    pub(super) fn pick(request: &Request) -> io::Result<oneshot::Receiver<Vec<File>>> {
        let input: HtmlInputElement = element("input")?;
        input.set_type("file");
        input.set_multiple(request.kind == Kind::OpenMany);
        if request.kind == Kind::Folder {
            input.set_attribute("webkitdirectory", "").map_err(error)?;
        } else {
            let types = request.file_types.iter().flat_map(|(_, spec)| spec.split(';'));
            let types: Vec<_> = types.filter(|t| *t != "*").map(|t| t.trim_start_matches('*')).collect();
            input.set_accept(&types.join(","));
        }
        let (sender, receiver) = oneshot::channel();
        let sender = Rc::new(RefCell::new(Some(sender)));
        let picker = input.clone();
        let done = Closure::<dyn FnMut()>::new(move || {
            let files = picker.files();
            let files = files.iter().flat_map(|files| (0..files.length()).filter_map(|i| files.get(i)));
            if let Some(sender) = sender.borrow_mut().take() {
                sender.send(files.collect()).ok();
            }
        });
        for event in ["change", "cancel"] {
            input.add_event_listener_with_callback(event, done.as_ref().unchecked_ref()).map_err(error)?;
        }
        // the input owns it from here
        done.forget();
        input.click();
        Ok(receiver)
    }

    pub(super) fn relative_path(file: &File) -> String {
        js_sys::Reflect::get(file, &"webkitRelativePath".into()).ok().and_then(|path| path.as_string()).unwrap_or_default()
    }

    pub(super) async fn read(file: &File) -> io::Result<Vec<u8>> {
        let buffer = JsFuture::from(file.array_buffer()).await.map_err(error)?;
        Ok(js_sys::Uint8Array::new(&buffer).to_vec())
    }

    pub(super) fn download(name: &str, contents: &[u8]) -> io::Result<()> {
        let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(contents));
        let blob = Blob::new_with_u8_array_sequence(&parts).map_err(error)?;
        let url = Url::create_object_url_with_blob(&blob).map_err(error)?;
        let link: HtmlAnchorElement = element("a")?;
        link.set_href(&url);
        link.set_download(name);
        link.click();
        Url::revoke_object_url(&url).map_err(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn types(filter: &[&'static str]) -> Vec<FileType> {
        open_types(&filter.iter().map(|&e| e.into()).collect::<Vec<_>>())
    }

    #[test]
    fn the_filter_is_one_entry_for_all_of_it_and_one_for_each() {
        assert_eq!(types(&[]), [("All files".to_string(), "*".to_string())]);
        assert_eq!(types(&["*"]), [("All files".to_string(), "*".to_string())]);
        assert_eq!(types(&[".txt"]), [("*.txt".to_string(), "*.txt".to_string())]);
        let images = types(&[".jpg", ".png"]);
        assert_eq!(images[0], ("Supported files (*.jpg;*.png)".to_string(), "*.jpg;*.png".to_string()));
        assert_eq!(images[1..].iter().map(|(_, spec)| spec.as_str()).collect::<Vec<_>>(), ["*.jpg", "*.png"]);
    }

    #[test]
    fn a_name_gets_the_default_extension_once() {
        assert_eq!(file_name("NewDocument", ".txt"), "NewDocument.txt");
        assert_eq!(file_name("notes.md", ".txt"), "notes.md");
        assert_eq!(file_name("", ".txt"), "Untitled.txt");
    }
}
