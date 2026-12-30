//! WinUI's JumpList: tasks and groups in the menu of the app's taskbar button.
use std::io;
use std::sync::Arc;

use gpui_kit::{App, Image, SharedString, Task};

/// `JumpListItem`: starts the app with `arguments` on its command line.
#[derive(Clone, Default)]
#[cfg_attr(not(windows), allow(dead_code))]
pub struct JumpListItem {
    arguments: SharedString,
    display_name: SharedString,
    description: SharedString,
    group_name: SharedString,
    logo: Option<Arc<Image>>,
}

impl JumpListItem {
    /// `CreateWithArguments`.
    pub fn new(arguments: impl Into<SharedString>, display_name: impl Into<SharedString>) -> Self {
        Self { arguments: arguments.into(), display_name: display_name.into(), ..Self::default() }
    }

    /// The tooltip.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = description.into();
        self
    }

    /// `GroupName`: items without one are the tasks at the bottom of the menu.
    pub fn group_name(mut self, group: impl Into<SharedString>) -> Self {
        self.group_name = group.into();
        self
    }

    /// Without one the item gets the app's icon.
    pub fn logo(mut self, logo: Arc<Image>) -> Self {
        self.logo = Some(logo);
        self
    }
}

/// `JumpList`: works for apps without a package too, which WinUI's doesn't.
/// Windows keeps the list after the app has closed. Windows only.
#[derive(Clone, Default)]
#[cfg_attr(not(windows), allow(dead_code))]
pub struct JumpList {
    items: Vec<JumpListItem>,
}

impl JumpList {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn item(mut self, item: JumpListItem) -> Self {
        self.items.push(item);
        self
    }

    pub fn items(mut self, items: impl IntoIterator<Item = JumpListItem>) -> Self {
        self.items.extend(items);
        self
    }

    /// `SaveAsync`: replaces the whole list; an empty one clears it. Items the user
    /// has removed from a group by hand stay away this once, as Windows demands.
    /// Fails if the user has turned recent items off, which hides groups; the tasks
    /// are saved all the same.
    pub fn save(self, cx: &mut App) -> Task<io::Result<()>> {
        system::save(self, cx)
    }
}

#[cfg(windows)]
mod system {
    use gpui_kit::SvgRenderer;
    use windows::Win32::Foundation::{E_ACCESSDENIED, PROPERTYKEY};
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
    };
    use windows::Win32::UI::Shell::Common::{IObjectArray, IObjectCollection};
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{
        DestinationList, EnumerableObjectCollection, GetCurrentProcessExplicitAppUserModelID, ICustomDestinationList, IShellLinkW, ShellLink,
    };
    use windows::core::{GUID, HSTRING, Interface as _, Result};

    use super::*;
    use crate::shell::{Registered, files};

    const PKEY_TITLE: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xf29f85e0_4ff9_1068_ab91_08002b27b3d9), pid: 2 };

    struct Apartment;

    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: pairs with the CoInitializeEx in `save`, on the same thread
            unsafe { CoUninitialize() };
        }
    }

    pub(super) fn save(list: JumpList, cx: &mut App) -> Task<io::Result<()>> {
        let folder = cx.try_global::<Registered>().map_or_else(|| "Jump list".into(), |app| app.id.clone());
        let svg = cx.svg_renderer();
        let (sender, receiver) = futures_channel::oneshot::channel();
        let thread = std::thread::Builder::new().name("jump-list".into()).spawn(move || {
            // SAFETY: this thread is the list's own
            let result = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok().map_err(io::Error::from).and_then(|()| {
                let _apartment = Apartment;
                write(&list, &folder, svg)
            });
            sender.send(result).ok();
        });
        cx.foreground_executor().spawn(async move {
            thread?;
            receiver.await.map_err(io::Error::other)?
        })
    }

    fn write(list: &JumpList, folder: &str, svg: SvgRenderer) -> io::Result<()> {
        let exe = HSTRING::from(std::env::current_exe()?.as_path());
        // SAFETY: plain COM calls on live objects of this thread
        unsafe {
            let destinations: ICustomDestinationList = CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER)?;
            let app = GetCurrentProcessExplicitAppUserModelID().ok();
            if let Some(app) = app {
                let id = app.to_hstring();
                CoTaskMemFree(Some(app.0 as *const _));
                destinations.SetAppID(&id)?;
            }
            let mut slots = 0;
            let removed: IObjectArray = destinations.BeginList(&mut slots)?;
            let removed = (0..removed.GetCount()?).filter_map(|i| arguments(&removed.GetAt::<IShellLinkW>(i).ok()?).ok()).collect::<Vec<_>>();
            let mut groups: Vec<&str> = Vec::new();
            for item in &list.items {
                if !groups.contains(&item.group_name.as_ref()) {
                    groups.push(&item.group_name);
                }
            }
            let mut denied = false;
            for group in groups {
                let links: IObjectCollection = CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?;
                let items = list.items.iter().filter(|item| item.group_name == group);
                // Windows refuses a group that brings back what the user removed
                for item in items.filter(|item| group.is_empty() || !removed.iter().any(|gone| item.arguments == gone.as_str())) {
                    links.AddObject(&link(item, &exe, folder, svg.clone())?)?;
                }
                let links: IObjectArray = links.cast()?;
                if links.GetCount()? == 0 {
                    continue;
                }
                if group.is_empty() {
                    destinations.AddUserTasks(&links)?;
                } else if let Err(error) = destinations.AppendCategory(&HSTRING::from(group), &links) {
                    if error.code() != E_ACCESSDENIED {
                        return Err(error.into());
                    }
                    denied = true;
                }
            }
            destinations.CommitList()?;
            if denied {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "Windows shows no groups while recent items in Jump Lists are turned off (Settings > Personalization > Start)",
                ));
            }
        }
        Ok(())
    }

    fn arguments(link: &IShellLinkW) -> Result<String> {
        let mut text = [0u16; 1024];
        // SAFETY: the call is given the buffer's length
        unsafe { link.GetArguments(&mut text)? };
        let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
        Ok(String::from_utf16_lossy(&text[..end]))
    }

    fn link(item: &JumpListItem, exe: &HSTRING, folder: &str, svg: SvgRenderer) -> io::Result<IShellLinkW> {
        let icon = item.logo.as_ref().map(|logo| files::icon(folder, logo, svg)).transpose()?;
        let icon = icon.map_or_else(|| exe.clone(), |icon| HSTRING::from(icon.as_path()));
        // SAFETY: plain COM calls; the strings outlive them
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(exe)?;
            link.SetArguments(&HSTRING::from(item.arguments.as_ref()))?;
            link.SetDescription(&HSTRING::from(item.description.as_ref()))?;
            link.SetIconLocation(&icon, 0)?;
            let store: IPropertyStore = link.cast()?;
            store.SetValue(&PKEY_TITLE, &PROPVARIANT::from(item.display_name.as_ref()))?;
            store.Commit()?;
            Ok(link)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_link_carries_the_item() {
            // SAFETY: the test's own thread
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() };
            let _apartment = Apartment;
            let item = JumpListItem::new("/compose \"a b\"", "New Message").description("Compose");
            let link = link(&item, &"C:\\app.exe".into(), "", SvgRenderer::new(Arc::new(()))).unwrap();
            assert_eq!(arguments(&link).unwrap(), "/compose \"a b\"");
            // SAFETY: reads back what `link` wrote
            let title = unsafe { link.cast::<IPropertyStore>().unwrap().GetValue(&PKEY_TITLE).unwrap() };
            assert_eq!(title.to_string(), "New Message");
        }
    }
}

#[cfg(not(windows))]
mod system {
    use super::*;

    pub(super) fn save(_: JumpList, _: &mut App) -> Task<io::Result<()>> {
        Task::ready(Err(io::Error::new(io::ErrorKind::Unsupported, "only Windows has jump lists")))
    }
}
