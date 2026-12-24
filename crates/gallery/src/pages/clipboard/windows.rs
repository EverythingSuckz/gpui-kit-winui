//! What gpui's clipboard leaves out, from Windows' own (`Windows.ApplicationModel.DataTransfer`).

use std::path::PathBuf;

use futures_channel::mpsc::{UnboundedReceiver, unbounded};
use windows::ApplicationModel::DataTransfer::{Clipboard, ClipboardContentOptions, DataPackage, DataPackageOperation};
use windows::Foundation::EventHandler;
use windows::Storage::{IStorageItem, StorageFile};
use windows::core::{HSTRING, Interface as _, Result};

pub(super) const AVAILABLE: bool = true;

pub(super) async fn write_files(paths: Vec<PathBuf>) -> Result<()> {
    let mut items: Vec<Option<IStorageItem>> = Vec::new();
    for path in paths {
        items.push(Some(StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_path()))?.await?.cast()?));
    }
    let package = DataPackage::new()?;
    package.SetStorageItemsReadOnly(&windows_collections::IIterable::from(items))?;
    package.SetRequestedOperation(DataPackageOperation::Copy)?;
    Clipboard::SetContent(&package)?;
    // so the files outlive the gallery
    Clipboard::Flush()
}

/// What the app that copied the files wants done with them.
pub(super) fn requested_operation() -> &'static str {
    match Clipboard::GetContent().and_then(|content| content.RequestedOperation()) {
        Ok(DataPackageOperation::Copy) => "Copy",
        Ok(DataPackageOperation::Move) => "Move",
        Ok(DataPackageOperation::Link) => "Link",
        _ => "None",
    }
}

pub(super) fn write_text(text: &str, history: bool, roaming: bool) -> Result<bool> {
    let package = DataPackage::new()?;
    package.SetText(&HSTRING::from(text))?;
    let options = ClipboardContentOptions::new()?;
    options.SetIsAllowedInHistory(history)?;
    options.SetIsRoamable(roaming)?;
    Clipboard::SetContentWithOptions(&package, &options)
}

/// Whether Windows keeps a clipboard history, and syncs it to other devices.
pub(super) fn enabled() -> Option<(bool, bool)> {
    Some((Clipboard::IsHistoryEnabled().ok()?, Clipboard::IsRoamingEnabled().ok()?))
}

pub(super) async fn formats() -> Result<Vec<String>> {
    let formats = Clipboard::GetContent()?.AvailableFormats()?;
    (0..formats.Size()?).map(|i| Ok(formats.GetAt(i)?.to_string())).collect()
}

pub(super) async fn clear() -> Result<()> {
    Clipboard::Clear()
}

/// Watches the clipboard until dropped.
pub(super) struct Monitor(i64);

impl Drop for Monitor {
    fn drop(&mut self) {
        Clipboard::RemoveContentChanged(self.0).ok();
    }
}

pub(super) fn monitor() -> Result<(Monitor, UnboundedReceiver<()>)> {
    let (sender, receiver) = unbounded();
    let token = Clipboard::ContentChanged(&EventHandler::new(move |_, _| {
        sender.unbounded_send(()).ok();
        Ok(())
    }))?;
    Ok((Monitor(token), receiver))
}
