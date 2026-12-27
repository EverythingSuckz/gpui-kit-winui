use std::collections::HashSet;
use std::sync::Arc;

use gpui_kit::{
    AnyElement, App, AppContext as _, Bounds, Context, FontWeight, Hsla, Image, ImageFormat, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Pixels, Render, SharedString, Size, Styled, WeakEntity, Window, WindowBounds, WindowControlArea,
    WindowOptions, point, TaskExt as _, prelude::FluentBuilder as _, px, rgb, size,
};
use gpui_kit_winui::tokens::{AccentShade, Paint, Source, keys};
use gpui_kit_winui::{
    ActiveWinUiTheme as _, BACKDROP, Button, ComboBox, MenuFlyout, MenuFlyoutItem, ProgressRing, TabView, TabViewCloseButtonOverlayMode,
    TabViewItem, TabViewWidthMode, TitleBar, ToggleSwitch, tab_selection_after_close, titlebar_options,
};

use crate::{Gallery, body, sample};
use gpui_kit_winui::zoom::{Div, div};

/// Symbol.Document, Placeholder, Home and MusicInfo.
const DOCUMENT: &str = "\u{e130}";
const PLACEHOLDER: &str = "\u{e18a}";
const HOME: &str = "\u{e10f}";
const MUSIC_INFO: &str = "\u{e142}";

// WinUI-Gallery's Assets/SampleMedia icons (cmd, powershell, linux)
const CMD_PNG: &[u8] =
    b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\x00\x00\x00\x10\x00\x00\x00\x10\x08\x06\x00\x00\x00\x1f\xf3\xff\
    \x61\x00\x00\x00\x06\x62\x4b\x47\x44\x00\xff\x00\xff\x00\xff\xa0\xbd\xa7\x93\x00\x00\x00\x09\x70\x48\x59\x73\x00\x00\x2e\x23\x00\
    \x00\x2e\x23\x01\x78\xa5\x3f\x76\x00\x00\x00\x93\x49\x44\x41\x54\x38\xcb\x63\x60\x18\x68\xc0\xd8\x3f\x69\xfa\x7f\x4a\x0c\x60\x61\
    \x60\x60\x60\x70\x71\xf7\x24\xa8\x70\xea\x82\x8d\x0c\xd9\x09\xfe\x28\xb4\xba\x24\x1b\xc4\x05\xd6\x56\x66\x64\xd9\x7e\xf4\xd8\x29\
    \x88\x0b\xcc\x4c\x8c\xc9\x32\xa0\x7f\xd2\x74\x06\x26\x4a\x03\x11\xc5\x80\xff\xff\xff\x33\xfc\xff\x8f\x19\xa6\xd8\xc4\x30\x0c\xf8\
    \xff\xff\x3f\x03\x23\x23\x23\x03\x23\x23\x23\x5c\x03\x3e\x8d\x58\x5d\x00\x8f\x5b\x46\x46\x14\x1a\x9f\x61\x58\x0d\x40\x77\x01\xb2\
    \x41\x58\xd3\x01\x4c\x11\xba\x06\x6c\x1a\xd1\xd5\xb0\x60\x73\x3a\xb1\xde\xc2\xe9\x05\x92\x93\x72\xff\xa4\xe9\x03\x97\x1b\x01\x36\
    \x2d\x36\xa1\xf7\x40\x08\x08\x00\x00\x00\x00\x49\x45\x4e\x44\xae\x42\x60\x82";
const POWERSHELL_PNG: &[u8] =
    b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\x00\x00\x00\x10\x00\x00\x00\x10\x08\x06\x00\x00\x00\x1f\xf3\xff\
    \x61\x00\x00\x00\x06\x62\x4b\x47\x44\x00\xff\x00\xff\x00\xff\xa0\xbd\xa7\x93\x00\x00\x00\x09\x70\x48\x59\x73\x00\x00\x2e\x23\x00\
    \x00\x2e\x23\x01\x78\xa5\x3f\x76\x00\x00\x02\x08\x49\x44\x41\x54\x38\xcb\xcd\x92\xbd\x6b\x53\x51\x18\xc6\x7f\xe7\xe3\xde\x9b\xe6\
    \xa3\x4d\xc5\x9b\xa8\x20\xda\xa2\xd5\x8a\x43\x84\x22\x9d\xd2\x14\x51\x10\x69\x71\x73\xd2\xea\xd0\x49\xa4\xd0\xc5\x41\xd4\xc5\xa1\
    \xfe\x07\x2e\x05\x05\x71\x71\xa8\x83\xba\x36\x55\x50\xc7\xe8\x20\x42\xe9\x07\x22\x36\x56\x1a\x4a\x4a\x6d\x93\xdc\x7b\x8e\xc3\x4d\
    \x9b\x58\xff\x00\x7d\xe1\xf0\x3e\x9c\xc3\xfb\xbc\xcf\x73\x78\xe0\x5f\x97\xd8\x01\xf9\x5b\xb3\xd7\xbd\xa4\x3f\x06\x20\x84\x04\x21\
    \x00\xb1\x8b\x85\x10\x80\x8c\xba\x88\xee\x85\x72\xd6\xf5\x0e\x41\xac\xf3\xc0\x44\x2a\x73\x22\x77\xb6\x17\xac\x09\xf9\x30\x5f\xc7\
    \x86\x01\xc6\x34\xb0\x26\xc4\x86\x0d\x8c\x09\xb0\x26\xc0\x04\x51\xd7\x5e\x12\xd9\xdc\x9e\xd6\x6e\x22\x87\xb5\x5c\xca\xc1\xed\x51\
    \xcd\xf0\x29\xd1\x1c\x08\xa3\x21\x13\x36\x71\xeb\x08\xa9\x4b\xb2\xe9\xa4\xe0\x74\xa4\xb1\x26\x64\x7a\xb6\xc6\x66\xcd\x72\x23\x2f\
    \x39\xb2\xaf\xd1\x1c\x8e\x36\xee\xc5\xda\x4b\x16\x25\x80\x72\x62\x43\xca\x89\x61\x4c\xc0\x62\xb9\xc1\x9d\x67\x1b\x48\xe5\x32\x75\
    \xcd\xa7\xc7\x97\x6d\x2a\x5a\x8a\x84\x72\x50\xda\x9b\x93\x00\x6e\xbc\xbb\xd0\xce\xbc\x50\xae\xf1\xe0\x79\x85\x44\x4c\x32\x35\x96\
    \xa1\xfe\xab\xd2\x92\x1e\x46\x24\xda\x4d\x80\x90\x45\x39\x3c\xf9\x3e\xad\x9c\x58\xae\xdd\x5b\x8f\x2f\x19\xbf\xd0\x09\xc0\xe7\xc5\
    \x15\xb6\xaa\x2b\x7f\xd9\x50\x4e\x47\x69\x66\xd2\x5b\xd7\x42\xa8\x82\x72\xe2\xbb\x8f\x23\x03\x1e\xe3\xe7\x53\x00\x3c\x7c\xfc\x86\
    \x99\x77\x15\x92\xdd\x47\xf7\x7c\x60\x80\x1b\xef\x2e\x02\x68\xa9\xdd\x21\xa1\x1c\xe2\x4e\xc8\xc4\xe5\x14\x83\x7d\x1e\x5f\x96\x7f\
    \x72\xef\x51\x91\xec\xc1\x1e\x6e\x5e\xe9\xc7\x5a\x03\xd6\x60\xad\xe1\xed\xc7\x55\x96\x56\x35\x52\x7b\x73\x00\x5a\xb9\x89\x82\x35\
    \x01\xa3\x03\x31\x06\xfb\x3c\x9e\xbe\x2e\x31\xfd\x72\x1e\x27\xdd\xcf\xc8\xe9\x2c\x57\xcf\xf9\x7f\x24\xef\x47\x79\x99\x6f\x1b\x59\
    \x80\x22\x80\xb8\x78\x7f\xc9\x2a\xb7\x03\x3f\x65\xa9\xaf\x7d\x62\x79\x4d\x92\xe8\x3a\xbc\x6b\xe9\xf8\xfe\x2a\x61\xb0\x0d\xd6\x52\
    \xdd\xdc\x66\xe1\xfb\x16\x99\xde\x7c\xe9\xd5\xdd\x43\x67\x00\xb4\x09\xeb\x2f\x6c\xdd\xa6\xcb\x15\x01\xe2\x24\x5d\x7e\x33\xaa\x44\
    \x11\xfe\x5a\xcb\x46\x71\x46\x40\xdc\x92\x3d\x06\x5e\xd2\x7f\xc2\x7f\x53\xbf\x01\x2c\x81\x1f\xf1\x5b\xac\x32\xeb\x00\x00\x00\x00\
    \x49\x45\x4e\x44\xae\x42\x60\x82";
const LINUX_PNG: &[u8] =
    b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\x00\x00\x00\x10\x00\x00\x00\x10\x08\x06\x00\x00\x00\x1f\xf3\xff\
    \x61\x00\x00\x00\x06\x62\x4b\x47\x44\x00\xff\x00\xff\x00\xff\xa0\xbd\xa7\x93\x00\x00\x00\x09\x70\x48\x59\x73\x00\x00\x2e\x23\x00\
    \x00\x2e\x23\x01\x78\xa5\x3f\x76\x00\x00\x02\x93\x49\x44\x41\x54\x38\xcb\x95\x92\x5f\x48\x53\x71\x14\xc7\xbf\xbf\x7b\x7f\xbb\xbb\
    \x77\xbb\xbb\xce\x5d\xc3\x39\xb1\xa9\x5b\x6c\x6d\x81\x9b\x21\x53\x83\xc0\x17\x91\x02\x0d\x92\x7a\x88\xf4\x65\x10\x49\x18\x3d\x06\
    \x91\xf4\xd0\xab\x42\x14\x18\xf4\x12\xd4\x43\x52\x90\x61\x45\x0f\x73\x51\x94\x11\x14\x88\xab\x29\x41\x35\x72\x96\x91\x86\xae\xb9\
    \x3f\xf7\xde\xfd\x7a\x10\xa3\xa6\x19\x7d\x9f\x0e\x87\x2f\x9f\x73\xf8\x9e\x03\x6c\x2d\x02\xe0\x04\x80\x34\x80\x02\x80\x09\x00\xb5\
    \xf8\x0f\xd5\x01\x98\x05\xc0\x28\xa5\x8c\x10\x52\x02\x70\x7a\x2b\x23\x5f\xde\xb0\xdb\xed\x90\x24\xc9\xdf\xdd\xdd\x33\x20\x8a\x16\
    \xf3\xf1\xbe\x7e\xe8\x5a\x91\xcc\xcf\xcf\x7f\x05\x30\x5e\xee\xa7\xe5\x8d\x1d\x55\x55\xa0\x82\x58\x72\x3b\x4d\xac\xd5\x63\x46\x1e\
    \xb3\x70\xd5\x54\x01\x80\x15\x00\x07\xc0\xd8\x16\xb0\xb2\xf4\x01\xba\xc1\x71\x96\x1f\x69\xb2\x2f\xa0\x61\x29\x23\x60\x6a\xd9\xb4\
    \x01\xa0\xff\x04\x70\x42\x25\xf2\x99\x5c\x8b\xe2\x39\x66\x5b\xb3\xad\xc0\xe5\x0b\xe3\x80\x54\xc2\xc3\x67\x67\x9b\x75\x5d\xdb\x0b\
    \xe0\xf9\x5f\x93\xe3\x38\x0e\x00\x82\xf5\xf5\xf5\x6f\x13\x89\x04\x33\x0c\x9d\x31\xc6\x58\x2a\x95\x62\x7e\xbf\x9f\x01\x98\x04\xe0\
    \xda\x2e\x7d\xab\x2c\xcb\x63\xd1\x68\x94\x69\x9a\xc6\x7e\xd7\xd0\xd0\x10\x53\x55\x95\x11\x42\x86\xb7\x0a\x1f\x66\xb3\x19\x82\x20\
    \xf4\x06\x02\x81\x5c\x2c\x16\x63\xe5\x9a\x99\x99\x61\xed\xed\xed\xcc\x66\xb3\x7d\x01\x10\xfe\xb5\xf5\x46\x51\x28\x14\x78\x51\x14\
    \x0f\x45\x22\x11\x31\x1c\x0e\x6f\x1a\xe0\xf5\x7a\xd1\xd9\xd9\x09\x55\x55\xab\x01\xb4\xfe\x01\xb0\x88\x04\x94\x83\xb5\x42\xca\x7b\
    \xbc\x9e\x3a\xd8\x6c\xca\x26\xc0\xbb\xb9\x37\x88\xc7\xe3\xb0\x5a\x65\x38\x1c\x95\x52\x43\x43\xfd\xfa\x23\x75\x45\x04\xf0\x3c\x51\
    \xfa\xba\xc4\xfe\x93\x3d\xc2\xd1\x85\x4f\x73\xe6\xe9\xf7\x04\xa1\x50\x18\x94\xae\x1f\x49\xd3\x74\x4c\x4d\x9c\x43\xf2\xd5\x3d\x84\
    \x1b\x73\xe8\x08\x61\xf1\xee\xe4\xe2\x7d\xb5\x82\x2b\xf1\xb7\x2e\x28\xd0\x0d\x44\x0f\xb6\x09\x23\x6e\x27\x2f\xa9\xf2\x1a\x46\xae\
    \xc5\xe1\x72\x87\xe0\xf7\xfb\x00\x00\xd9\x6c\x06\x4b\xc9\xab\xe8\x6e\xf9\x8e\xd6\x20\x85\x62\x61\xd5\x45\x1d\xf1\xb6\xa0\x69\x81\
    \x6b\xde\x6d\x82\x62\x21\x95\x76\x99\xa3\x25\x06\x38\x1d\x14\x83\x87\x25\x48\xa6\x1c\x0c\xa3\x84\x62\xb1\x88\x64\xe2\x35\x58\x3e\
    \x0d\xc1\xb4\x1e\x99\x2c\x71\xce\xc6\x1a\xbe\x63\xf8\x94\x0c\x0a\x0f\x45\x36\xcf\x72\x0b\xdf\x8c\x65\xc5\xca\xc9\x36\x0b\x11\x9a\
    \x1a\x75\x8c\xde\x38\x9f\xbd\x39\xf6\x68\x51\xd7\x8b\x7a\x6a\xf6\x89\xe3\x62\xff\xaa\xca\xc0\x91\x8f\x9f\x8d\xf4\xd4\x1b\xfd\xd2\
    \xcb\xa4\x7e\x7d\x60\x38\x03\xb2\xbf\xc9\x84\xe5\x55\xa6\x78\x6a\x79\x9f\xdb\xc9\x05\x7d\x3b\xe9\x11\x49\x40\xcd\x83\x17\xc5\x2b\
    \xb7\x1f\x17\x62\x00\xb4\xf0\x2e\xba\x67\xb0\x57\xba\x2c\x98\x88\xf0\x74\x5a\x3b\x33\x3a\x9e\xbb\x23\x0a\x04\xf9\x22\xc3\x4f\x79\
    \xc8\xfd\x34\xea\xa7\xaa\x87\x00\x00\x00\x00\x49\x45\x4e\x44\xae\x42\x60\x82";

#[derive(Clone)]
enum DocIcon {
    Glyph(&'static str),
    Image(Arc<Image>),
}

#[derive(Clone)]
struct Doc {
    key: usize,
    name: SharedString,
    icon: DocIcon,
    closable: bool,
    /// Which of SamplePage1 to 3 it shows.
    page: Option<usize>,
}

/// One sample's TabItems and SelectedIndex.
struct Tabs {
    docs: Vec<Doc>,
    selected: Option<usize>,
    next: usize,
}

impl Tabs {
    fn new<const N: usize>(tabs: [(&'static str, DocIcon, bool, Option<usize>); N]) -> Self {
        let docs = tabs
            .into_iter()
            .enumerate()
            .map(|(key, (name, icon, closable, page))| Doc { key, name: name.into(), icon, closable, page })
            .collect();
        Self { docs, selected: Some(0), next: N }
    }

    fn documents(names: [&'static str; 3], icon: &'static str) -> Self {
        Self::new([0, 1, 2].map(|i| (names[i], DocIcon::Glyph(icon), true, Some(i))))
    }

    /// CreateNewTab (or CreateNewMyData) with the index it takes.
    fn add(&mut self, prefix: &str, icon: &'static str) {
        let index = self.docs.len();
        let key = self.next;
        self.next += 1;
        let name = format!("{prefix} {index}").into();
        self.docs.push(Doc { key, name, icon: DocIcon::Glyph(icon), closable: true, page: Some(index % 3) });
        self.selected.get_or_insert(index);
    }

    fn close(&mut self, index: usize) {
        if index >= self.docs.len() {
            return;
        }
        self.docs.remove(index);
        self.selected = self.selected.and_then(|s| tab_selection_after_close(s, index, self.docs.len()));
    }

    /// A drag keeps the selected tab selected. The context menu's RemoveAt and
    /// Insert leave the selection with the tab that filled the gap.
    fn move_tab(&mut self, from: usize, to: usize, dragged: bool) {
        if from >= self.docs.len() || to >= self.docs.len() {
            return;
        }
        let mut selected = self.selected.map(|i| self.docs[i].key);
        let doc = self.docs.remove(from);
        if !dragged && selected == Some(doc.key) {
            selected = self.docs.get(from).or(self.docs.last()).map(|d| d.key);
        }
        self.docs.insert(to, doc);
        self.selected = selected.and_then(|key| self.docs.iter().position(|d| d.key == key));
    }
}

/// State the page's samples keep between frames.
pub(crate) struct State {
    tabs: [Tabs; 9],
    /// SizeToContent is picked at first.
    width_mode: usize,
    /// Always is picked at first.
    overlay_mode: usize,
}

/// The least the TitleBar's caption buttons and drag region take.
const TITLE_BAR_MIN: f32 = 212.;

const ADDING: usize = 0;
const MARKUP: usize = 1;
const BOUND: usize = 2;
const KEYBOARD: usize = 3;
const STRIP: usize = 4;
const WIDTHS: usize = 5;
const CLOSE: usize = 6;
const COLOR: usize = 7;
const ACCENT: usize = 8;

impl State {
    pub(crate) fn new(_window: &mut Window, _cx: &mut Context<Gallery>) -> Self {
        let documents = || Tabs::documents(["Document 0", "Document 1", "Document 2"], DOCUMENT);
        let fixed = |closable: bool| {
            Tabs::new([
                ("Home", DocIcon::Glyph(HOME), closable, Some(0)),
                ("Tab 2 Has Longer Text", DocIcon::Glyph(MUSIC_INFO), closable, Some(1)),
                ("Third Tab", DocIcon::Glyph(PLACEHOLDER), closable, Some(2)),
            ])
        };
        let image = |bytes: &[u8]| DocIcon::Image(Arc::new(Image::from_bytes(ImageFormat::Png, bytes.to_vec())));
        Self {
            tabs: [
                documents(),
                Tabs::documents(["Document 0", "Document 1", "Document 2"], PLACEHOLDER),
                Tabs::documents(["MyData Doc 0", "MyData Doc 1", "MyData Doc 2"], PLACEHOLDER),
                documents(),
                documents(),
                fixed(false),
                fixed(true),
                Tabs::new([
                    ("CMD Prompt", image(CMD_PNG), false, None),
                    ("PowerShell", image(POWERSHELL_PNG), false, None),
                    ("Windows Subsystem for Linux", image(LINUX_PNG), false, None),
                ]),
                documents(),
            ],
            width_mode: 0,
            overlay_mode: 1,
        }
    }
}

fn update(this: &WeakEntity<Gallery>, cx: &mut App, f: impl FnOnce(&mut State)) {
    this.update(cx, |g, cx| {
        f(&mut g.tab_view);
        cx.notify();
    })
    .ok();
}

/// TabViewHelper.PopulateTabViewContextMenu.
fn tab_menu(this: &WeakEntity<Gallery>, sample: usize, index: usize, count: usize) -> Option<MenuFlyout> {
    let item = |text: &'static str, to: usize| {
        let this = this.clone();
        MenuFlyoutItem::new(text).on_click(move |_, cx| update(&this, cx, |s| s.tabs[sample].move_tab(index, to, false)))
    };
    let left = (index > 0).then(|| item("Move tab left", index - 1));
    let right = (index + 1 < count).then(|| item("Move tab right", index + 1));
    (left.is_some() || right.is_some()).then(|| MenuFlyout::new().items(left.into_iter().chain(right)))
}

/// A SamplePages grid cell: a MinHeight tile with a margin, `weight` star columns wide.
fn tile(weight: f32, margin: f32, color: u32) -> Div {
    div().flex_grow(weight).flex_basis(px(0.)).min_w_0().h(px(150.)).m(px(margin)).bg(Hsla::from(rgb(color)))
}

fn row(children: impl IntoIterator<Item = Div>) -> Div {
    div().flex().w_full().children(children)
}

const LOREM: &str = "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. Ut enim ad minim veniam, quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea commodo consequat. Duis aute irure dolor in reprehenderit in voluptate velit esse cillum dolore eu fugiat nulla pariatur. Excepteur sint occaecat cupidatat non proident, sunt in culpa qui officia deserunt mollit anim id est laborum.";
const DARK_GRAY: u32 = 0xa9a9a9;
const LIGHT_GRAY: u32 = 0xd3d3d3;

/// WinUI-Gallery's SampleSupport/SamplePages 1 to 3.
fn sample_page(page: usize, cx: &App) -> Div {
    let accent = cx.winui().color(keys::SYSTEM_CONTROL_BACKGROUND_ACCENT_BRUSH);
    let page_root = div().flex().flex_col().w_full();
    match page {
        0 => page_root
            .child(
                div().flex().child(div().flex_none().min_w(px(250.)).m(px(5.)).bg(accent)).child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .child(row([tile(1., 6., DARK_GRAY), tile(1., 6., LIGHT_GRAY)]))
                        .child(row([tile(1., 6., LIGHT_GRAY), tile(1., 6., DARK_GRAY)])),
                ),
            )
            .child(body(LOREM).mx(px(6.)).my(px(12.))),
        1 => page_root.child(
            div().flex().items_start().child(div().flex_none().w(px(150.)).h(px(200.)).m(px(12.)).bg(accent)).child(
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h(px(200.))
                    .m(px(12.))
                    .child(
                        div()
                            .mb(px(12.))
                            .text_size(px(28.))
                            .line_height(px(36.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Lorem ipsum dolor sit amet, consectetur adipiscing elit"),
                    )
                    .child(body(LOREM)),
            ),
        ),
        _ => page_root
            .child(
                div().flex().child(div().flex_grow(2.).flex_basis(px(0.)).min_h(px(310.)).m(px(5.)).bg(Hsla::from(rgb(LIGHT_GRAY)))).child(
                    div()
                        .flex_grow(2.)
                        .flex_basis(px(0.))
                        .flex()
                        .flex_col()
                        .child(row([tile(1., 5., DARK_GRAY), tile(1., 5., LIGHT_GRAY)]))
                        .child(row([tile(1., 5., 0x808080), tile(1., 5., DARK_GRAY)])),
                ),
            )
            .child(body(LOREM).m(px(5.))),
    }
}

/// The TextBlocks above some of the TabViews.
fn lines(texts: &[&'static str], between: f32, after: f32) -> Div {
    div().flex().flex_col().gap(px(between)).mb(px(after)).children(texts.iter().map(|t| body(*t)))
}

fn base_text(text: &'static str) -> Div {
    body(text).font_weight(FontWeight::SEMIBOLD)
}

/// A sample's TabView with its tabs, selection and reordering wired up.
fn tab_view(id: &'static str, sample: usize, state: &State, this: &WeakEntity<Gallery>) -> TabView {
    let tabs = &state.tabs[sample];
    let items = tabs.docs.iter().map(|doc| {
        let mut item = TabViewItem::new(doc.key.to_string(), doc.name.clone()).closable(doc.closable);
        item = match &doc.icon {
            DocIcon::Glyph(glyph) => item.icon(*glyph),
            DocIcon::Image(image) => item.icon_image(image.clone()),
        };
        match doc.page {
            Some(page) => item.content(move |_, cx| sample_page(page, cx)),
            None => item,
        }
    });
    let select = this.clone();
    let reorder = this.clone();
    let view = TabView::new(id)
        .items(items)
        .selected_index(tabs.selected)
        .on_selection_change(move |index, _, cx| {
            let index = *index;
            update(&select, cx, |s| s.tabs[sample].selected = Some(index))
        })
        .on_reorder(move |from, to, _, cx| update(&reorder, cx, |s| s.tabs[sample].move_tab(from, to, true)));
    // the data-bound tabs have no ContextFlyout
    if sample == BOUND {
        return view;
    }
    let menu = this.clone();
    let count = tabs.docs.len();
    view.context_flyout(move |index| tab_menu(&menu, sample, index, count))
}

/// The same with the add and close buttons handled.
fn editable(view: TabView, sample: usize, prefix: &'static str, icon: &'static str, this: &WeakEntity<Gallery>) -> TabView {
    let add = this.clone();
    let close = this.clone();
    view.on_add_tab(move |_, cx| update(&add, cx, |s| s.tabs[sample].add(prefix, icon))).on_close_requested(move |index, _, cx| {
        let index = *index;
        update(&close, cx, |s| s.tabs[sample].close(index))
    })
}

/// `MinHeight="475" Margin="-12"`, as most of the page's TabViews.
fn filling(view: TabView) -> TabView {
    view.min_h(px(475.)).m(px(-12.))
}

fn stack(text: Div, view: TabView) -> Div {
    div().self_stretch().flex().flex_col().child(text).child(view)
}

impl Gallery {
    pub(crate) fn tab_view_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let state = &self.tab_view;
        let doc_view = |id, at| editable(tab_view(id, at, state, &this), at, "Document", DOCUMENT, &this);

        let adding = filling(doc_view("tab-view-adding", ADDING));
        let markup = filling(doc_view("tab-view-markup", MARKUP));
        let bound = filling(editable(tab_view("tab-view-bound", BOUND, state, &this), BOUND, "MyData Doc", PLACEHOLDER, &this));

        let accelerators = this.clone();
        let keyboard = stack(
            lines(
                &[
                    "- Ctrl+T opens a new tab",
                    "- Ctrl+W closes the selected tab",
                    "- Ctrl+1 to Ctrl+8 selects that number tab",
                    "- Ctrl+9 selects the last tab (regardless of the number of tabs)",
                ],
                0.,
                24.,
            ),
            filling(doc_view("tab-view-keyboard", KEYBOARD)),
        )
        .on_key_down(move |event: &KeyDownEvent, _, cx| {
            let modifiers = event.keystroke.modifiers;
            if !modifiers.control || modifiers.alt || modifiers.shift {
                return;
            }
            let key = event.keystroke.key.as_str();
            let number = key.parse::<usize>().ok().filter(|n| (1..=9).contains(n));
            if key != "t" && key != "w" && number.is_none() {
                return;
            }
            update(&accelerators, cx, |s| {
                let tabs = &mut s.tabs[KEYBOARD];
                match (key, number) {
                    ("t", _) => tabs.add("Document", DOCUMENT),
                    ("w", _) => {
                        if let Some(i) = tabs.selected.filter(|i| tabs.docs[*i].closable) {
                            tabs.close(i);
                        }
                    }
                    (_, Some(9)) => tabs.selected = tabs.docs.len().checked_sub(1),
                    (_, Some(n)) if n <= tabs.docs.len() => tabs.selected = Some(n - 1),
                    _ => {}
                }
            });
            cx.stop_propagation();
        });

        let strip = stack(
            lines(
                &[
                    "You can put any content in the TabStripHeader and TabStripFooter areas",
                    "If your TabView is used inside the app's titlebar area, use the TabStripFooter to specify a custom drag region",
                    "See TabViewWindowingSamplePage.xaml and *.cs files to see the complete code",
                ],
                12.,
                24.,
            ),
            filling(doc_view("tab-view-strip", STRIP))
                .tab_width_mode(TabViewWidthMode::SizeToContent)
                .tab_strip_header(base_text("TabStripHeader Content").mx(px(8.)).my(px(6.)))
                .tab_strip_footer(base_text("TabStripFooter Content").m(px(6.)))
                .tab_strip_footer_right(true),
        );

        const WIDTH_MODES: [(&str, TabViewWidthMode); 3] = [
            ("SizeToContent", TabViewWidthMode::SizeToContent),
            ("Equal", TabViewWidthMode::Equal),
            ("Compact", TabViewWidthMode::Compact),
        ];
        let (width_name, width_mode) = WIDTH_MODES[state.width_mode];
        let widths = filling(tab_view("tab-view-widths", WIDTHS, state, &this)).add_button_visible(false).tab_width_mode(width_mode);
        let width_options = {
            let this = this.clone();
            ComboBox::new("TabWidthBehaviorComboBox")
                .header("TabWidthBehavior")
                .items(WIDTH_MODES.map(|m| m.0.to_string()))
                .selected_index(Some(state.width_mode))
                .on_change(move |sel: &usize, _, cx| {
                    let sel = *sel;
                    update(&this, cx, |s| s.width_mode = sel)
                })
                .w(px(150.))
        };

        // the combo box's items, and the enum value each one sets
        const OVERLAY_MODES: [(&str, &str, TabViewCloseButtonOverlayMode); 3] = [
            ("Auto", "Auto", TabViewCloseButtonOverlayMode::Auto),
            ("Always", "Always", TabViewCloseButtonOverlayMode::Always),
            ("OnHover", "OnPointerOver", TabViewCloseButtonOverlayMode::OnPointerOver),
        ];
        let (_, overlay_name, overlay_mode) = OVERLAY_MODES[state.overlay_mode];
        let close =
            filling(tab_view("tab-view-close", CLOSE, state, &this)).add_button_visible(false).close_button_overlay_mode(overlay_mode);
        let close_options = {
            let this = this.clone();
            ComboBox::new("TabCloseButtonOverlayModeComboBox")
                .header("TabViewItem CloseButtonOverlayMode")
                .items(OVERLAY_MODES.map(|m| m.0.to_string()))
                .selected_index(Some(state.overlay_mode))
                .on_change(move |sel: &usize, _, cx| {
                    let sel = *sel;
                    update(&this, cx, |s| s.overlay_mode = sel)
                })
                .w(px(150.))
        };

        let color = stack(
            lines(&["Use BitmapIcon.ShowAsMonochrome=\"False\" to display full color icons in the TabViewItem"], 0., 12.),
            tab_view("tab-view-color", COLOR, state, &this)
                .add_button_visible(false)
                .tab_width_mode(TabViewWidthMode::SizeToContent)
                .min_w(px(490.)),
        );

        let theme = cx.winui();
        let shade = if theme.is_dark() { AccentShade::Dark2 } else { AccentShade::Light2 };
        let accent = theme.paint(Paint { source: Source::Accent(shade), opacity: 1. });
        let accent_view = filling(doc_view("tab-view-accent", ACCENT)).strip_background(accent);

        // a browser page is one window
        let web = cfg!(target_family = "wasm");
        let launch = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(12.))
            .child(
                Button::new("tab-view-launch").label("Click here to launch the sample").disabled(web).on_click(|_, window, cx| open_sample(window, cx)),
            )
            .when(web, |d| d.child(body("This sample opens a second window, which a browser page can't. Run the gallery on the desktop to try it.")));

        vec![
            self.example("tab-view-adding", sample(include_str!("../../samples/TabViewAddingClosing.txt"), &[]), adding, None, None, cx),
            self.example("tab-view-markup", sample(include_str!("../../samples/TabViewDefinedInMarkup.txt"), &[]), markup, None, None, cx),
            self.example("tab-view-bound", sample(include_str!("../../samples/TabViewBoundCollection.txt"), &[]), bound, None, None, cx),
            self.example("tab-view-keyboard", sample(include_str!("../../samples/TabViewKeyboarding.txt"), &[]), keyboard, None, None, cx),
            self.example("tab-view-strip", sample(include_str!("../../samples/TabViewStripHeaderFooter.txt"), &[]), strip, None, None, cx),
            self.example(
                "tab-view-widths",
                sample(include_str!("../../samples/TabViewTabWidths.txt"), &[("TabWidthMode", width_name.into())]),
                widths,
                None,
                Some(width_options.into_any_element()),
                cx,
            ),
            self.example(
                "tab-view-close",
                sample(include_str!("../../samples/TabViewCloseButton.txt"), &[("CloseButtonOverlayMode", overlay_name.into())]),
                close,
                None,
                Some(close_options.into_any_element()),
                cx,
            ),
            self.example("tab-view-color", sample(include_str!("../../samples/TabViewColorIcons.txt"), &[]), color, None, None, cx),
            self.example("tab-view-accent", sample(include_str!("../../samples/TabViewAccentStrip.txt"), &[]), accent_view, None, None, cx),
            self.example(
                "tab-view-windowing",
                sample(include_str!("../../samples/TabViewWindowing.txt"), &[]),
                launch,
                None,
                None,
                cx,
            ),
        ]
    }
}

/// TabViewWindowingSamplePage: a TabView as its window's title bar. Tabs can't
/// be torn out into windows of their own.
struct Windowing {
    tabs: Tabs,
    /// Each tab's ToggleSwitch, by key.
    on: HashSet<usize>,
}

const SAMPLE_SIZE: Size<Pixels> = Size { width: px(1000.), height: px(620.) };

fn open_sample(window: &mut Window, cx: &mut App) {
    let at = window.bounds().center() - point(SAMPLE_SIZE.width / 2., SAMPLE_SIZE.height / 2.);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(at, SAMPLE_SIZE))),
        window_min_size: Some(size(px(500.), px(300.))),
        display_id: window.display(cx).map(|d| d.id()),
        titlebar: Some(titlebar_options("TabView sample")),
        window_background: BACKDROP,
        inactive_frame_interval: None,
        ..Default::default()
    };
    let view = |_: &mut Window, cx: &mut App| {
        cx.new(|_| Windowing { tabs: Tabs::documents(["Item 0", "Item 1", "Item 2"], PLACEHOLDER), on: HashSet::new() })
    };
    gpui_kit::open_window(options, cx, view).detach_and_log_err(cx);
}

impl Windowing {
    /// TabContentSampleControl.
    fn content(name: &str, key: usize, on: bool, this: &WeakEntity<Self>) -> Div {
        let this = this.clone();
        let text = |size: f32, line: f32, weight, text: SharedString| {
            div().text_size(px(size)).line_height(px(line)).font_weight(weight).child(text)
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_start()
            .p(px(12.))
            .child(text(28., 36., FontWeight::SEMIBOLD, name.replace("Item", "Page").into()))
            .child(text(20., 28., FontWeight::SEMIBOLD, "Each window has its own tabs.".into()))
            .child(body("Notice that each tab keeps its state: turn the ToggleSwitch on, and it is still on when you come back to the tab."))
            .child(div().my(px(8.)).child(ToggleSwitch::new(("windowing-toggle", key)).header("Turn on ProgressRing").checked(on).on_click(
                move |on: &bool, _, cx| {
                    let on = *on;
                    this.update(cx, |s, cx| {
                        if on { s.on.insert(key) } else { s.on.remove(&key) };
                        cx.notify();
                    })
                    .ok();
                },
            )))
            .when(on, |d| d.child(ProgressRing::new()))
    }
}

impl Render for Windowing {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity().downgrade();
        let items = self.tabs.docs.iter().map(|doc| {
            let (this, name, key, on) = (this.clone(), doc.name.clone(), doc.key, self.on.contains(&doc.key));
            let item = TabViewItem::new(key.to_string(), name.clone()).content(move |_, _| Self::content(&name, key, on, &this));
            match &doc.icon {
                DocIcon::Glyph(glyph) => item.icon(*glyph),
                DocIcon::Image(image) => item.icon_image(image.clone()),
            }
        });
        // the footer is the drag region: all the strip leaves free beside its 240px tabs
        let free = window.viewport_size().width - px(self.tabs.docs.len() as f32 * 240. + 64.);
        let footer = div().w(free.max(px(TITLE_BAR_MIN))).h(px(40.)).window_control_area(WindowControlArea::Drag);
        let theme = cx.winui();
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .font_family(theme.font_family.clone())
            .text_size(px(14.))
            .text_color(theme.color(keys::TEXT_FILL_COLOR_PRIMARY))
            .child(
                TabView::new("windowing")
                    .items(items)
                    .selected_index(self.tabs.selected)
                    .flex_1()
                    .tab_strip_footer(footer)
                    .on_selection_change(cx.listener(|s, index: &usize, _, cx| {
                        s.tabs.selected = Some(*index);
                        cx.notify();
                    }))
                    .on_reorder({
                        let this = this.clone();
                        move |from, to, _, cx| {
                            this.update(cx, |s, cx| {
                                s.tabs.move_tab(from, to, true);
                                cx.notify();
                            })
                            .ok();
                        }
                    })
                    .on_add_tab({
                        let this = this.clone();
                        move |_, cx| {
                            this.update(cx, |s, cx| {
                                s.tabs.add("Item", PLACEHOLDER);
                                cx.notify();
                            })
                            .ok();
                        }
                    })
                    .on_close_requested(cx.listener(|s, index: &usize, window, cx| {
                        s.on.remove(&s.tabs.docs[*index].key);
                        s.tabs.close(*index);
                        // CloseWindowIfEmpty
                        if s.tabs.docs.is_empty() {
                            window.remove_window();
                        }
                        cx.notify();
                    })),
            )
            // the caption buttons sit in the window's corner, over the strip
            .child(div().absolute().top_0().right_0().w(px(TITLE_BAR_MIN)).child(TitleBar::new("").compact(true)))
    }
}
