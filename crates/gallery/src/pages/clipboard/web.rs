//! What gpui's clipboard leaves out, from the browser's own.

use futures_channel::mpsc::{UnboundedReceiver, unbounded};
use gpui_kit::Image;
use wasm_bindgen::{JsCast as _, JsValue, closure::Closure};
use wasm_bindgen_futures::JsFuture;

type Result<T> = std::result::Result<T, String>;

pub(super) const AVAILABLE: bool = false;

fn error(value: JsValue) -> String {
    let message = js_sys::Reflect::get(&value, &"message".into()).ok().and_then(|m| m.as_string());
    message.unwrap_or_else(|| format!("{value:?}"))
}

fn clipboard() -> Result<web_sys::Clipboard> {
    let window = web_sys::window().filter(|w| w.is_secure_context());
    Ok(window.ok_or("browsers allow this only on https:// pages")?.navigator().clipboard())
}

/// gpui writes only text here.
pub(super) async fn write_image(picture: &Image) -> Result<()> {
    let clipboard = clipboard()?;
    // the one format browsers take
    let mut png = Vec::new();
    let decoded = image::load_from_memory(picture.bytes()).map_err(|e| e.to_string())?;
    decoded.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).map_err(|e| e.to_string())?;
    let options = web_sys::BlobPropertyBag::new();
    options.set_type("image/png");
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(png.as_slice()));
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options).map_err(error)?;
    let data = js_sys::Object::new();
    js_sys::Reflect::set(&data, &"image/png".into(), &blob).map_err(error)?;
    let item = web_sys::ClipboardItem::new_with_record_from_str_to_blob_promise(&data).map_err(error)?;
    JsFuture::from(clipboard.write(&js_sys::Array::of1(&item))).await.map_err(error)?;
    Ok(())
}

pub(super) async fn formats() -> Result<Vec<String>> {
    let items = JsFuture::from(clipboard()?.read()).await.map_err(error)?;
    let items: Vec<web_sys::ClipboardItem> = js_sys::Array::from(&items).iter().map(|item| item.unchecked_into()).collect();
    Ok(items.iter().flat_map(|item| item.types().to_vec()).filter_map(|t| JsValue::from(t).as_string()).collect())
}

pub(super) async fn clear() -> Result<()> {
    JsFuture::from(clipboard()?.write_text("")).await.map_err(error)?;
    Ok(())
}

/// Watches the clipboard until dropped.
pub(super) struct Monitor(web_sys::Clipboard, Closure<dyn FnMut()>);

impl Drop for Monitor {
    fn drop(&mut self) {
        self.0.remove_event_listener_with_callback("clipboardchange", self.1.as_ref().unchecked_ref()).ok();
    }
}

pub(super) fn monitor() -> Result<(Monitor, UnboundedReceiver<()>)> {
    let clipboard = clipboard()?;
    if !js_sys::Reflect::has(&clipboard, &"onclipboardchange".into()).unwrap_or(false) {
        return Err("this browser doesn't report clipboard changes".into());
    }
    let (sender, receiver) = unbounded();
    let changed = Closure::<dyn FnMut()>::new(move || {
        sender.unbounded_send(()).ok();
    });
    clipboard.add_event_listener_with_callback("clipboardchange", changed.as_ref().unchecked_ref()).map_err(error)?;
    Ok((Monitor(clipboard, changed), receiver))
}
