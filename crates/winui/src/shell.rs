//! What notifications and jump lists share: who the app is, and pictures as
//! files the shell can read.
use std::sync::Arc;

use gpui_kit::{App, Global, Image, SharedString};

#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone)]
pub(crate) struct Registered {
    pub id: SharedString,
    pub name: SharedString,
    pub logo: Option<Arc<Image>>,
}

impl Global for Registered {}

/// Tells the system who the app is: `AppNotificationManager.Register`. Call it
/// before the first window opens.
///
/// `id` is the app's AppUserModelID, such as `Contoso.Notes`. Notifications show
/// `name` and `logo`, and jump lists belong to the id. A packaged app (MSIX) has
/// all three in its manifest, which wins.
pub fn register_app(id: impl Into<SharedString>, name: impl Into<SharedString>, logo: Option<Arc<Image>>, cx: &mut App) {
    let app = Registered { id: id.into(), name: name.into(), logo };
    cx.set_app_identity(&app.id, &app.name);
    cx.set_global(app);
}

#[cfg(windows)]
pub(crate) mod files {
    use std::hash::{DefaultHasher, Hash as _, Hasher as _};
    use std::io;
    use std::path::PathBuf;

    use gpui_kit::{Image, ImageFormat, SvgRenderer};
    use image::codecs::ico::{IcoEncoder, IcoFrame};
    use image::{ExtendedColorType, RgbaImage, imageops};
    use windows::Win32::Foundation::{APPMODEL_ERROR_NO_PACKAGE, ERROR_SUCCESS};
    use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;

    /// Whether the app runs from an MSIX package.
    pub(crate) fn packaged() -> bool {
        let mut length = 0;
        // SAFETY: asks for the length only
        let result = unsafe { GetCurrentPackageFullName(&mut length, None) };
        result != APPMODEL_ERROR_NO_PACKAGE && (result == ERROR_SUCCESS || length > 0)
    }

    fn pixels(image: &Image, svg: SvgRenderer) -> io::Result<RgbaImage> {
        let data = image.to_image_data(svg).map_err(io::Error::other)?;
        let size = data.size(0);
        let mut bytes = data.as_bytes(0).ok_or(io::ErrorKind::InvalidData)?.to_vec();
        bytes.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
        RgbaImage::from_raw(size.width.0 as u32, size.height.0 as u32, bytes).ok_or_else(|| io::ErrorKind::InvalidData.into())
    }

    /// The shell reads pictures long after the call, even once the app has closed.
    fn keep(app: &str, image: &Image, kind: &str, make: impl FnOnce() -> io::Result<Vec<u8>>) -> io::Result<PathBuf> {
        let folder = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
        let folder = folder.join(app).join("Shell pictures");
        let mut hasher = DefaultHasher::new();
        image.bytes.hash(&mut hasher);
        let path = folder.join(format!("{:016x}.{kind}", hasher.finish()));
        if !path.exists() {
            std::fs::create_dir_all(&folder)?;
            // renamed into place, so nothing ever sees half a picture
            let partial = path.with_extension(format!("{kind}.{}", std::process::id()));
            std::fs::write(&partial, make()?)?;
            std::fs::rename(&partial, &path)?;
        }
        Ok(path)
    }

    pub(crate) fn picture(app: &str, image: &Image, svg: SvgRenderer) -> io::Result<PathBuf> {
        let kind = match image.format {
            ImageFormat::Jpeg => "jpg",
            ImageFormat::Gif => "gif",
            _ => "png",
        };
        keep(app, image, kind, || {
            if matches!(image.format, ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Gif) {
                return Ok(image.bytes.clone());
            }
            let mut png = io::Cursor::new(Vec::new());
            pixels(image, svg)?.write_to(&mut png, image::ImageFormat::Png).map_err(io::Error::other)?;
            Ok(png.into_inner())
        })
    }

    /// As an .ico with the sizes lists and menus ask for at each scale.
    pub(crate) fn icon(app: &str, image: &Image, svg: SvgRenderer) -> io::Result<PathBuf> {
        keep(app, image, "ico", || ico(&pixels(image, svg)?))
    }

    pub(super) fn ico(picture: &RgbaImage) -> io::Result<Vec<u8>> {
        let side = picture.width().max(picture.height());
        let mut square = RgbaImage::new(side, side);
        imageops::replace(&mut square, picture, ((side - picture.width()) / 2) as i64, ((side - picture.height()) / 2) as i64);
        let frames = [16, 20, 24, 32, 40, 48, 64].map(|size| {
            let small = imageops::resize(&square, size, size, imageops::FilterType::Lanczos3);
            IcoFrame::as_png(&small, size, size, ExtendedColorType::Rgba8)
        });
        let frames = frames.into_iter().collect::<Result<Vec<_>, _>>().map_err(io::Error::other)?;
        let mut out = Vec::new();
        IcoEncoder::new(&mut out).encode_images(&frames).map_err(io::Error::other)?;
        Ok(out)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn icons_hold_every_size() {
        let ico = files::ico(&image::RgbaImage::from_pixel(72, 40, image::Rgba([1, 2, 3, 255]))).unwrap();
        assert_eq!(&ico[..6], [0, 0, 1, 0, 7, 0]);
        // the second entry's width and height
        assert_eq!(&ico[22..24], [20, 20]);
    }
}
