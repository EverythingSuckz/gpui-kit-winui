//! A WinUI-Gallery-shaped shell for comparing gpui-kit-winui against the real
//! WinUI 3 Gallery. Page text, sample headers and source come from
//! microsoft/WinUI-Gallery (MIT).

mod catalog;
mod control_images;
mod highlight;
mod home;
mod home_acrylic;
mod more_pages;
mod pages;
mod pull_to_refresh_page;
mod repeater_page;
mod reposition;
mod split;
#[cfg(test)]
mod stress;
use reposition::Reposition;

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::base::input::{InputEvent, InputState, TextareaState};
use gpui_kit::{
    AnyElement, App, Bounds, Context, ElementId, Corners, Entity, FontWeight, HighlightStyle, Hsla, Image, ImageFormat, IntoElement,
    ParentElement, Render, SharedString, Styled, WeakEntity, Window, WindowBounds, WindowOptions, img, prelude::*,
    ObjectFit, Pixels, ScrollHandle, point, px, rgb, size,
};
use gpui_kit_winui::{
    ActiveWinUiTheme as _, AutoSuggestBox, TextChangeReason, Button, ButtonVariants as _, Checkbox, ColorPicker, ColorPickerState, ColorSpectrumShape, ComboBox,
    Expander, FlipView, SettingsCard, SettingsExpander, WinUiTheme, Flyout, FlyoutHandle, FlyoutPlacement, Frame, FrameState, GridView, ItemsLayout, ItemsView, ListView, MenuFlyout, MenuFlyoutItem, NavItem, NavigationTransition, NavigationView, NumberBox,
    NumberBoxChanged, NumberBoxState, ProgressRing, RadioButton, RatingControl, RequestedTheme, RepeatButton, ScrollViewer, Slider,
    SelectionMode, SliderState, SplitButton, TextBox, ThemeVariant, TreeDrop, TreeView, TreeViewNode, TickPlacement, TitleBar, ToggleButton, ToggleSplitButton, ToggleSwitch,
    templates::Override, titlebar_options, tokens::keys,
};
use gpui_kit_winui::zoom::{self, Div, div};

const FONTS: [&str; 5] = ["Arial", "Comic Sans MS", "Courier New", "Segoe UI", "Times New Roman"];
const COLOURS: [&str; 4] = ["Blue", "Green", "Red", "Yellow"];
const CHOICES: [&str; 3] = ["Green", "Yellow", "White"];
const ICONOGRAPHY: &str = "The icons below use Segoe Fluent Icons on Windows 11 and Segoe MDL2 Assets on Windows 10.";
const BUILT: [&str; 95] = [
    "AppNotification",
    "BadgeNotificationManager",
    "JumpList",
    "Clipboard",
    "StoragePickers",
    "SystemBackdrops",
    "PageTransition",
    "ThemeTransition",
    "ImplicitTransition",
    "ConnectedAnimation",
    "ParallaxView",
    "Button",
    "DropDownButton",
    "HyperlinkButton",
    "RepeatButton",
    "SplitButton",
    "ToggleSplitButton",
    "ToggleButton",
    "CheckBox",
    "ColorPicker",
    "RadioButton",
    "ToggleSwitch",
    "Slider",
    "RatingControl",
    "TextBox",
    "ComboBox",
    "ListView",
    "FlipView",
    "GridView",
    "ItemsRepeater",
    "ItemsView",
    "PullToRefresh",
    "TreeView",
    "NumberBox",
    "ProgressRing",
    "Flyout",
    "MenuFlyout",
    "Expander",
    "ScrollViewer",
    "NavigationView",
    "TitleBar",
    "InfoBadge",
    "InfoBar",
    "ProgressBar",
    "PersonPicture",
    "PipsPager",
    "BreadcrumbBar",
    "SelectorBar",
    "AppBarButton",
    "AppBarToggleButton",
    "AppBarSeparator",
    "ContentDialog",
    "TeachingTip",
    "TabView",
    "CommandBar",
    "CommandBarFlyout",
    "MenuBar",
    "PasswordBox",
    "AutoSuggestBox",
    "ToolTip",
    "CalendarView",
    "CalendarDatePicker",
    "DatePicker",
    "TimePicker",
    "SplitView",
    "PagerControl",
    "SwipeControl",
    "Pivot",
    "Popup",
    "Border",
    "Canvas",
    "Grid",
    "StackPanel",
    "RelativePanel",
    "VariableSizedWrapGrid",
    "WrapPanel",
    "LayoutPanel",
    "Viewbox",
    "TextBlock",
    "RichTextBlock",
    "Image",
    "IconElement",
    "Line",
    "Shape",
    "EasingFunction",
    "CompactSizing",
    "TableView",
    "Chart",
    "ScrollView",
    "AnnotatedScrollBar",
    "SemanticZoom",
    "RichEditBox",
    "AppWindow",
    "AppWindowTitleBar",
    "Windowing",
];
const SWATCHES: [(&str, u32); 8] = [
    ("Red", 0xff0000),
    ("Orange", 0xffa500),
    ("Yellow", 0xffff00),
    ("Green", 0x008000),
    ("Blue", 0x0000ff),
    ("Indigo", 0x4b0082),
    ("Violet", 0xee82ee),
    ("Gray", 0x808080),
];
const SYMBOL_LIST: &str = "\u{e8fd}";
const SYMBOL_BULLETS: &str = "\u{ea37}";
const FONT_SIZES: [f32; 14] = [8., 9., 10., 11., 12., 14., 16., 18., 20., 24., 28., 36., 48., 72.];
const LOREM: &str = "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. Tempor commodo ullamcorper a lacus.";

fn link(text: String, url: String) -> MenuFlyoutItem {
    MenuFlyoutItem::new(text).icon("\u{e8a7}").on_click(move |_, cx| cx.open_url(&url))
}

/// The header's Documentation menu: our API on docs.rs (once ported) and WinUI's own reference.
/// The gpui-kit-winui type a page shows, and the WinUI one it ports.
fn api_names(page: &str) -> (&str, &str) {
    let ours = match page {
        "DropDownButton" | "HyperlinkButton" => "Button",
        "PullToRefresh" => "RefreshContainer",
        other => other,
    };
    (ours, if page == "PullToRefresh" { "RefreshContainer" } else { page })
}

/// Where a page's copy-link button points: the gallery on GitHub Pages.
const SITE: &str = "https://gpui-kit-winui.wrench.rocks/";

/// PageHeader's API details flyout: the Rust type, then the WinUI one it ports.
fn api_details(page: &str) -> Flyout {
    let page = page.to_string();
    Flyout::new(move |_, _, cx| {
        let t = cx.winui();
        let secondary = t.color(keys::TEXT_FILL_COLOR_SECONDARY);
        let divider = t.color(keys::DIVIDER_STROKE_COLOR_DEFAULT);
        let (ours, winui) = api_names(&page);
        let caption = |text: &'static str| div().text_size(px(12.)).line_height(px(16.)).text_color(secondary).child(text);
        let code = |text: String| div().mt(px(4.)).font_family(family("Cascadia Mono")).text_size(px(12.)).line_height(px(16.)).child(text);
        div()
            .flex()
            .flex_col()
            .min_w(px(420.))
            .max_w(px(800.))
            .when(home::is_built(&page), |d| {
                d.child(caption("gpui-kit-winui type"))
                    .child(code(format!("gpui_kit_winui::{ours}")))
                    .child(div().h(px(1.)).bg(divider).mx(px(-12.)).my(px(12.)))
            })
            .child(caption("Ports the WinUI type"))
            .child(code(format!("Microsoft.UI.Xaml.Controls.{}{winui}", if winui == "Popup" { "Primitives." } else { "" })))
    })
    .placement(FlyoutPlacement::Bottom)
}

fn docs_menu(page: &str) -> MenuFlyout {
    let menu = MenuFlyout::new().placement(FlyoutPlacement::Bottom);
    if home::DESIGN.contains(&page) {
        return menu.items(pages::design::docs(page).iter().map(|(title, url)| link(title.to_string(), url.to_string())));
    }
    let (ours, winui) = api_names(page);
    let menu = match home::is_built(page) {
        true => menu.item(link(format!("gpui-kit-winui API: {ours}"), format!("https://docs.rs/gpui-kit-winui/latest/gpui_kit_winui/?search={ours}"))),
        false => menu,
    };
    menu.item(link(
            format!("WinUI API: {winui}"),
            format!(
                "https://learn.microsoft.com/windows/windows-app-sdk/api/winrt/microsoft.ui.xaml.controls.{}{}",
                if winui == "Popup" { "primitives." } else { "" },
                winui.to_lowercase()
            ),
        ))
}

/// The header's Source menu: the control's file in the library and the page's in the gallery.
fn source_menu(page: &str) -> MenuFlyout {
    let control = match page {
        "Button" | "DropDownButton" | "HyperlinkButton" | "RepeatButton" | "ToggleButton" => "button".to_string(),
        "SplitButton" | "ToggleSplitButton" => "split_button".to_string(),
        "CheckBox" => "checkbox".to_string(),
        "RadioButton" => "radio".to_string(),
        "RatingControl" => "rating".to_string(),
        "PullToRefresh" => "refresh_container".to_string(),
        "AppBarToggleButton" | "AppBarSeparator" => "app_bar_button".to_string(),
        other => other.chars().enumerate().fold(String::new(), |mut s, (i, c)| {
            if c.is_uppercase() && i > 0 {
                s.push('_');
            }
            s.push(c.to_ascii_lowercase());
            s
        }),
    };
    let sample = match page {
        "ItemsRepeater" => "repeater_page".to_string(),
        "PullToRefresh" => "pull_to_refresh_page".to_string(),
        "NumberBox" | "ProgressRing" | "Flyout" | "Expander" | "ScrollViewer" | "NavigationView" | "TitleBar" => "more_pages".to_string(),
        _ if pages::FILES.contains(&control.as_str()) => format!("pages/{control}"),
        _ => "main".to_string(),
    };
    let blob = format!("{}/blob/main/crates", home::REPO);
    let menu = MenuFlyout::new().placement(FlyoutPlacement::Bottom);
    let menu = match home::DESIGN.contains(&page) {
        true => menu.item(link("Theme resources source code".into(), format!("{blob}/winui/src/tokens/mod.rs"))),
        false => menu.item(link("Control source code".into(), format!("{blob}/winui/src/{control}.rs"))),
    };
    menu.item(link("Sample page source code".into(), format!("{blob}/gallery/src/{sample}.rs")))
}

fn message(number: usize, sent: bool) -> (String, String, bool) {
    let now = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
    let (hour, am) = match now.hour() {
        0 => (12, true),
        h @ 1..=11 => (h, true),
        12 => (12, false),
        h => (h - 12, false),
    };
    let stamp = format!(
        "{}/{}/{} {}:{:02}:{:02} {}",
        u8::from(now.month()),
        now.day(),
        now.year(),
        hour,
        now.minute(),
        now.second(),
        if am { "AM" } else { "PM" }
    );
    (format!("Message {number}"), stamp, sent)
}

const DUMMY_TEXTS: [&str; 8] = [
    "Lorem ipsum dolor sit amet, consectetur adipiscing elit. Integer id facilisis lectus. Cras nec convallis ante, quis pulvinar tellus. Integer dictum accumsan pulvinar. Pellentesque eget enim sodales sapien vestibulum consequat.",
    "Nullam eget mattis metus. Donec pharetra, tellus in mattis tincidunt, magna ipsum gravida nibh, vitae lobortis ante odio vel quam.",
    "Quisque accumsan pretium ligula in faucibus. Mauris sollicitudin augue vitae lorem cursus condimentum quis ac mauris. Pellentesque quis turpis non nunc pretium sagittis. Nulla facilisi. Maecenas eu lectus ante. Proin eleifend vel lectus non tincidunt. Fusce condimentum luctus nisi, in elementum ante tincidunt nec.",
    "Aenean in nisl at elit venenatis blandit ut vitae lectus. Praesent in sollicitudin nunc. Pellentesque justo augue, pretium at sem lacinia, scelerisque semper erat. Ut cursus tortor at metus lacinia dapibus.",
    "Ut consequat magna luctus justo egestas vehicula. Integer pharetra risus libero, et posuere justo mattis et.",
    "Proin malesuada, libero vitae aliquam venenatis, diam est faucibus felis, vitae efficitur erat nunc non mauris. Suspendisse at sodales erat.",
    "Aenean vulputate, turpis non tincidunt ornare, metus est sagittis erat, id lobortis orci odio eget quam. Suspendisse ex purus, lobortis quis suscipit a, volutpat vitae turpis.",
    "Duis facilisis, quam ut laoreet commodo, elit ex aliquet massa, non varius tellus lectus et nunc. Donec vitae risus ut ante pretium semper. Phasellus consectetur volutpat orci, eu dapibus turpis. Fusce varius sapien eu mattis pharetra.",
];

fn random_counts(n: usize) -> Vec<(u32, u32)> {
    let mut seed = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64) | 1;
    let mut next = move |lo: u32, hi: u32| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        lo + (seed % (hi - lo) as u64) as u32
    };
    (0..n).map(|_| (next(100, 999), next(10, 99))).collect()
}

/// A node of the TreeView samples: TreeViewPage's documents and ExplorerItems.
#[derive(Clone)]
struct DocNode {
    name: SharedString,
    folder: bool,
    children: Vec<DocNode>,
}

fn doc(name: &str, children: Vec<DocNode>) -> DocNode {
    DocNode { name: name.to_string().into(), folder: !children.is_empty(), children }
}

fn folder(name: &str, children: Vec<DocNode>) -> DocNode {
    DocNode { folder: true, ..doc(name, children) }
}

fn documents() -> Vec<DocNode> {
    vec![
        doc("Work Documents", vec![doc("XYZ Functional Spec", vec![]), doc("Feature Schedule", vec![])]),
        doc(
            "Personal Documents",
            vec![doc("Home Remodel", vec![doc("Contractor Contact Info", vec![]), doc("Paint Color Scheme", vec![])])],
        ),
    ]
}

fn explorer() -> Vec<DocNode> {
    vec![
        folder("Documents", vec![doc("ProjectProposal", vec![]), doc("BudgetReport", vec![])]),
        folder("Projects", vec![doc("Project Plan", vec![])]),
    ]
}

fn take_node(nodes: &mut Vec<DocNode>, name: &SharedString) -> Option<(Option<SharedString>, usize, DocNode)> {
    if let Some(i) = nodes.iter().position(|n| &n.name == name) {
        return Some((None, i, nodes.remove(i)));
    }
    for node in nodes.iter_mut() {
        if let Some((parent, i, found)) = take_node(&mut node.children, name) {
            return Some((parent.or_else(|| Some(node.name.clone())), i, found));
        }
    }
    None
}

fn children_mut<'a>(nodes: &'a mut [DocNode], parent: &SharedString) -> Option<&'a mut Vec<DocNode>> {
    for node in nodes.iter_mut() {
        if &node.name == parent {
            return Some(&mut node.children);
        }
        if let Some(found) = children_mut(&mut node.children, parent) {
            return Some(found);
        }
    }
    None
}

/// Moves `name` to `drop`, whose index counts the node still in place.
fn move_node(nodes: &mut Vec<DocNode>, name: &SharedString, drop: TreeDrop) {
    let Some((from, at, node)) = take_node(nodes, name) else { return };
    let index = if from == drop.parent && at < drop.index { drop.index - 1 } else { drop.index };
    let list = match &drop.parent {
        None => Some(nodes),
        Some(p) => children_mut(nodes, p),
    };
    if let Some(list) = list {
        list.insert(index.min(list.len()), node);
    }
}

fn folder_image() -> Arc<Image> {
    static IMAGE: std::sync::OnceLock<Arc<Image>> = std::sync::OnceLock::new();
    IMAGE.get_or_init(|| Arc::new(Image::from_bytes(ImageFormat::Png, include_bytes!("../assets/folder.png").to_vec()))).clone()
}

fn scenery() -> &'static [Arc<Image>] {
    static IMAGES: std::sync::OnceLock<Vec<Arc<Image>>> = std::sync::OnceLock::new();
    IMAGES.get_or_init(|| {
        let bytes: [&[u8]; 5] = [
            include_bytes!("../assets/cliff.jpg"),
            include_bytes!("../assets/grapes.jpg"),
            include_bytes!("../assets/rainier.jpg"),
            include_bytes!("../assets/sunset.jpg"),
            include_bytes!("../assets/valley.jpg"),
        ];
        bytes.iter().map(|b| Arc::new(Image::from_bytes(ImageFormat::Jpeg, b.to_vec()))).collect()
    })
}

fn control_infos() -> &'static [(&'static str, Arc<Image>)] {
    static ITEMS: std::sync::OnceLock<Vec<(&'static str, Arc<Image>)>> = std::sync::OnceLock::new();
    ITEMS.get_or_init(|| {
        let png = |b: &[u8]| Arc::new(Image::from_bytes(ImageFormat::Png, b.to_vec()));
        let code = png(include_bytes!("../assets/ControlImages/CodeTagIcon.png"));
        let access = png(include_bytes!("../assets/ControlImages/Accessibility.png"));
        vec![
            ("Resources", code.clone()),
            ("Style", code.clone()),
            ("Binding", code.clone()),
            ("Templates", code.clone()),
            ("Custom & User Controls", png(include_bytes!("../assets/ControlImages/CustomControls.png"))),
            ("XAML Conditions", code),
            ("Scratch Pad", png(include_bytes!("../assets/ControlImages/ScratchPad.png"))),
            ("Color", png(include_bytes!("../assets/ControlImages/ColorPaletteResources.png"))),
            ("Geometry", png(include_bytes!("../assets/ControlImages/Shape.png"))),
            ("Iconography", png(include_bytes!("../assets/ControlImages/IconElement.png"))),
            ("Spacing", png(include_bytes!("../assets/ControlImages/CompactSizing.png"))),
            ("Typography", png(include_bytes!("../assets/ControlImages/TextBlock.png"))),
            ("Color Contrast", access.clone()),
            ("Keyboard Navigation", access.clone()),
            ("Screen Reader", access),
        ]
    })
}

fn landscape(n: usize) -> Arc<Image> {
    static IMAGES: std::sync::OnceLock<Vec<Arc<Image>>> = std::sync::OnceLock::new();
    let images = IMAGES.get_or_init(|| {
        let bytes: [&[u8]; 13] = [
            include_bytes!("../assets/LandscapeImage1.jpg"),
            include_bytes!("../assets/LandscapeImage2.jpg"),
            include_bytes!("../assets/LandscapeImage3.jpg"),
            include_bytes!("../assets/LandscapeImage4.jpg"),
            include_bytes!("../assets/LandscapeImage5.jpg"),
            include_bytes!("../assets/LandscapeImage6.jpg"),
            include_bytes!("../assets/LandscapeImage7.jpg"),
            include_bytes!("../assets/LandscapeImage8.jpg"),
            include_bytes!("../assets/LandscapeImage9.jpg"),
            include_bytes!("../assets/LandscapeImage10.jpg"),
            include_bytes!("../assets/LandscapeImage11.jpg"),
            include_bytes!("../assets/LandscapeImage12.jpg"),
            include_bytes!("../assets/LandscapeImage13.jpg"),
        ];
        bytes.iter().map(|b| Arc::new(Image::from_bytes(ImageFormat::Jpeg, b.to_vec()))).collect()
    });
    images[n - 1].clone()
}

/// A font family the samples name. The browser has only the fonts loaded into
/// gpui, which panics on any other, so these map onto those there.
fn family(name: &'static str) -> &'static str {
    if !cfg!(target_family = "wasm") {
        name
    } else if matches!(name, "Cascadia Mono" | "Consolas" | "Courier New") {
        "Cascadia Mono"
    } else {
        "Selawik"
    }
}

fn logo() -> Arc<Image> {
    static LOGO: std::sync::OnceLock<Arc<Image>> = std::sync::OnceLock::new();
    LOGO.get_or_init(|| Arc::new(Image::from_bytes(ImageFormat::Svg, include_bytes!("../../../docs/logo.svg").to_vec()))).clone()
}

fn contact_row_in(first: &str, last: &str, company: &str, fill: Hsla) -> Div {
    div()
        .flex()
        .items_center()
        .child(div().m(px(6.)).size(px(32.)).rounded_full().bg(fill))
        .child(
            div()
                .flex()
                .flex_col()
                .child(div().ml(px(12.)).mt(px(6.)).font_weight(FontWeight::SEMIBOLD).child(format!("{first} {last}")))
                .child(div().ml(px(12.)).mb(px(6.)).child(company.to_string())),
        )
}

fn contacts() -> Vec<(&'static str, &'static str, &'static str)> {
    let lines: Vec<&str> = include_str!("../assets/Contacts.txt").lines().map(str::trim).collect();
    lines.as_chunks::<3>().0.iter().map(|c| (c[0], c[1], c[2])).collect()
}

struct Sample {
    header: String,
    xaml: String,
    /// The same sample written with gpui-kit-winui.
    rust: String,
    /// Its options need more than the usual 320.
    wide_options: bool,
}

impl Sample {
    fn wide_options(mut self) -> Self {
        self.wide_options = true;
        self
    }
}

fn sample(src: &str, subs: &[(&str, String)]) -> Sample {
    let (mut header, mut xaml, mut rust) = (String::new(), String::new(), String::new());
    let mut target = &mut header;
    for line in src.lines() {
        match line.trim_end() {
            "--- header" => target = &mut header,
            "--- xaml" => target = &mut xaml,
            "--- rust" => target = &mut rust,
            _ => {
                target.push_str(line);
                target.push('\n');
            }
        }
    }
    let fill = |s: &mut String| {
        for (key, value) in subs {
            *s = s.replace(&format!("$({key})"), value);
        }
        while let Some(start) = s.find("$(") {
            let Some(len) = s[start..].find(')') else { break };
            s.replace_range(start..start + len + 1, "");
        }
        *s = s.trim().replace('\t', "    ");
    };
    fill(&mut xaml);
    fill(&mut rust);
    Sample { header: header.trim().to_string(), xaml, rust, wide_options: false }
}

struct Gallery {
    /// The window is under 740 wide: sample options go below the sample.
    narrow: bool,
    /// The window is under 641 wide, WinUI Gallery's NarrowLayout: 16px margins.
    phone: bool,
    more: more_pages::State,
    info_badge: pages::info_badge::State,
    info_bar: pages::info_bar::State,
    progress_bar: pages::progress_bar::State,
    person_picture: pages::person_picture::State,
    pips_pager: pages::pips_pager::State,
    breadcrumb_bar: pages::breadcrumb_bar::State,
    selector_bar: pages::selector_bar::State,
    app_bar_button: pages::app_bar_button::State,
    content_dialog: pages::content_dialog::State,
    teaching_tip: pages::teaching_tip::State,
    tab_view: pages::tab_view::State,
    command_bar: pages::command_bar::State,
    command_bar_flyout: pages::command_bar_flyout::State,
    menu_bar: pages::menu_bar::State,
    menu_flyout: pages::menu_flyout::State,
    password_box: pages::password_box::State,
    auto_suggest_box: pages::auto_suggest_box::State,
    tool_tip: pages::tool_tip::State,
    calendar_view: pages::calendar_view::State,
    date_picker: pages::date_picker::State,
    time_picker: pages::time_picker::State,
    split_view: pages::split_view::State,
    pager_control: pages::pager_control::State,
    swipe_control: pages::swipe_control::State,
    popup: pages::popup::State,
    border_page: pages::border::State,
    canvas: pages::canvas::State,
    grid: pages::grid::State,
    stack_panel: pages::stack_panel::State,
    variable_sized_wrap_grid: pages::variable_sized_wrap_grid::State,
    wrap_panel: pages::wrap_panel::State,
    layout_panel: pages::layout_panel::State,
    viewbox: pages::viewbox::State,
    text_block: pages::text_block::State,
    rich_text_block: pages::rich_text_block::State,
    image: pages::image::State,
    icon_element: pages::icon_element::State,
    line: pages::line::State,
    shape: pages::shape::State,
    easing_function: pages::easing_function::State,
    color_page: pages::color::State,
    design: pages::design::State,
    iconography: pages::iconography::State,
    compact_sizing: pages::compact_sizing::State,
    table_view: pages::table_view::State,
    chart: pages::chart::State,
    scroll_view: pages::scroll_view::State,
    annotated_scroll_bar: pages::annotated_scroll_bar::State,
    semantic_zoom: pages::semantic_zoom::State,
    rich_edit_box: pages::rich_edit_box::State,
    app_window: pages::app_window::State,
    app_window_title_bar: pages::app_window_title_bar::State,
    windowing: pages::windowing::State,
    app_notification: pages::app_notification::State,
    badge_notification: pages::badge_notification::State,
    jump_list: pages::jump_list::State,
    clipboard: pages::clipboard::State,
    storage_pickers: pages::storage_pickers::State,
    page_transition: pages::page_transition::State,
    theme_transition: pages::theme_transition::State,
    implicit_transition: pages::implicit_transition::State,
    connected_animation: pages::connected_animation::State,
    parallax_view: pages::parallax_view::State,
    grid_basic_sel: Vec<usize>,
    grid_basic_click: Option<usize>,
    grid_spacing: [Entity<NumberBoxState>; 3],
    grid_styled_sel: Vec<usize>,
    grid_items: Vec<usize>,
    grid_template: usize,
    grid_rtl: bool,
    grid_flags: [bool; 4],
    grid_mode: usize,
    grid_content_sel: Vec<usize>,
    grid_content_click: Option<usize>,
    grid_content_touched: bool,
    items_basic_sel: Vec<usize>,
    items_basic_invoked: Option<usize>,
    items_layout: usize,
    items_lined: [Entity<NumberBoxState>; 2],
    items_small_lines: bool,
    items_stack_spacing: Entity<NumberBoxState>,
    items_grid: [Entity<NumberBoxState>; 3],
    items_swap_sel: Vec<usize>,
    items_mode: usize,
    items_sel: Vec<usize>,
    items_sel_touched: bool,
    items_invoke_enabled: bool,
    items_invoked: Option<usize>,
    trees: [Vec<DocNode>; 4],
    rep_bars: Vec<f32>,
    rep_layout: usize,
    rep_rng: repeater_page::Rng,
    rep_feed: usize,
    rep_flow_vertical: bool,
    rep_flow_align: usize,
    rep_flow_spacing: [Entity<SliderState>; 2],
    rep_realized: usize,
    rep_anim_scroll: ScrollHandle,
    rep_color: Option<usize>,
    rep_recipes: Vec<repeater_page::Recipe>,
    rep_filter: Entity<InputState>,
    rep_desc: bool,
    ptr_items: [Vec<String>; 2],
    ptr_added: [usize; 2],
    ptr_sel: [Vec<usize>; 2],
    ptr_scroll: [ScrollHandle; 2],
    list_dd: [Vec<(String, String, String)>; 2],
    list_dd_sel: [Vec<usize>; 2],
    list_sticky: bool,
    list_grouped_sel: Vec<usize>,
    list_restore: ScrollHandle,
    list_saved: Option<(usize, Pixels)>,
    list_restore_sel: Vec<usize>,
    list_into: ScrollHandle,
    list_into_index: Entity<NumberBoxState>,
    list_into_leading: bool,
    list_into_sel: Vec<usize>,
    data_counts: Vec<(u32, u32)>,
    list_images_sel: Vec<usize>,
    list_messages: Vec<(String, String, bool)>,
    list_filters: [Entity<InputState>; 3],
    list_filtered: Vec<usize>,
    list_filtered_sel: Vec<usize>,
    list_context: Vec<usize>,
    list_context_sel: Vec<usize>,
    list_basic: Vec<usize>,
    list_modes: Vec<usize>,
    list_mode: usize,
    page: SharedString,
    /// The pages been to, and the way between them.
    frame: Entity<FrameState<SharedString>>,
    pane_open: bool,
    favourites: Vec<SharedString>,
    links_scroll: ScrollHandle,
    /// The header tiles' paging scroll: from, to, start.
    links_anim: Option<(f32, f32, web_time::Instant)>,
    copied_at: Option<web_time::Instant>,
    theme_system: bool,
    /// The page's samples in another theme than the app's (the header's theme button).
    sample_theme: Option<ThemeVariant>,
    /// When the page came in.
    entered: web_time::Instant,
    /// `entered` and `sample_theme` of the page before, while that one leaves.
    left: (web_time::Instant, Option<ThemeVariant>),
    transition: NavigationTransition,
    /// The Home page shows favourites rather than what's new.
    home_favourites: bool,
    /// The section picked in the Home page's Known limitations.
    limits_tab: usize,
    search: Entity<InputState>,
    /// Page ids matching the search text, in WinUI Gallery's order.
    search_hits: Vec<&'static str>,
    /// The results page's filter, for the query it was picked on.
    search_filter: Option<(SharedString, SharedString)>,
    /// Samples showing their XAML rather than their Rust.
    xaml_tab: HashMap<&'static str, bool>,
    /// When each sample's code was last shown, for its drop-in.
    code_shown: HashMap<&'static str, web_time::Instant>,
    /// Where each sample sat last frame, for the page's reposition transition,
    /// and the page content's top they are measured from.
    places: std::cell::RefCell<HashMap<&'static str, reposition::Places>>,
    places_page: std::cell::RefCell<SharedString>,
    page_origin: std::rc::Rc<std::cell::Cell<f32>>,
    views: Option<split::Views>,
    page_slot: split::Slot,
    lifts: split::Lifts,
    /// A page transition is running.
    navigating: bool,
    button_disabled: bool,
    button_output: Option<SharedString>,
    button2_output: Option<SharedString>,
    toggle_on: bool,
    toggle_disabled: bool,
    two_state: Option<bool>,
    three_state: Option<Option<bool>>,
    options: [bool; 3],
    radio_choice: Option<usize>,
    background: usize,
    border: usize,
    switch_simple: bool,
    switch_work: bool,
    text_simple: Entity<InputState>,
    text_name: Entity<InputState>,
    colour: Option<usize>,
    font: Option<usize>,
    hyperlink_disabled: bool,
    repeat_disabled: bool,
    repeat_clicks: u32,
    split_colour: u32,
    split_text: Entity<TextareaState>,
    list_text: Entity<TextareaState>,
    list_checked: bool,
    list_symbol: &'static str,
    sliders: [Entity<SliderState>; 4],
    slider_options: [Entity<NumberBoxState>; 4],
    snap_to_ticks: bool,
    rating: Option<f32>,
    rating_caption: &'static str,
    rating_clear: bool,
    rating_read_only: bool,
    placeholder: Entity<SliderState>,
    color: Entity<ColorPickerState>,
    color_flags: [bool; 7],
    color_ring: bool,
    font_size: f32,
    font_size_text: Entity<InputState>,
}

impl Gallery {
    fn navigate(&mut self, page: SharedString, cx: &mut Context<Self>) {
        if page != self.page {
            self.frame.update(cx, |frame, cx| frame.navigate(page, self.transition, cx));
            self.turned(cx);
        }
    }

    fn go_back(&mut self, cx: &mut Context<Self>) {
        if self.frame.update(cx, |frame, cx| frame.go_back(cx)) {
            self.turned(cx);
        }
    }

    /// Takes over the frame's new page.
    fn turned(&mut self, cx: &mut Context<Self>) {
        self.page = self.frame.read(cx).page().clone();
        self.left = (std::mem::replace(&mut self.entered, web_time::Instant::now()), self.sample_theme.take());
        self.design = Default::default();
        url_page::set(&self.page);
        cx.notify();
    }
}

/// The page to open: argv[1] on the desktop, the URL hash (`#ListView`) on the web.
mod url_page {
    #[cfg(target_family = "wasm")]
    pub fn initial() -> Option<String> {
        let hash = web_sys::window()?.location().hash().ok()?;
        let page = js_sys::decode_uri_component(hash.trim_start_matches('#')).ok()?.as_string()?;
        (!page.is_empty()).then_some(page)
    }

    #[cfg(not(target_family = "wasm"))]
    pub fn initial() -> Option<String> {
        // what the jump list starts the gallery with isn't a page
        std::env::args().nth(1).filter(|page| !page.starts_with('/'))
    }

    /// Each page is its own history entry, so the browser's Back goes to the page before.
    #[cfg(target_family = "wasm")]
    pub fn set(page: &str) {
        if initial().as_deref() != Some(page)
            && let Some(window) = web_sys::window()
        {
            let _ = window.location().set_hash(page);
        }
    }

    #[cfg(not(target_family = "wasm"))]
    pub fn set(_: &str) {}

    /// Follows the hash when the browser changes it (Back, Forward, an edited address).
    #[cfg(target_family = "wasm")]
    pub fn watch(cx: &mut gpui_kit::Context<super::Gallery>) {
        use wasm_bindgen::{JsCast as _, closure::Closure};
        let this = cx.entity().downgrade();
        let app = cx.to_async();
        let listener = Closure::<dyn FnMut()>::new(move || {
            let page = initial().unwrap_or_else(|| "Home".into());
            let _ = app.update(|cx| {
                this.update(cx, |g, cx| {
                    if g.page.as_ref() == page {
                    } else if g.frame.read(cx).back_stack().last().is_some_and(|last| last.as_ref() == page) {
                        // the browser's Back
                        g.go_back(cx);
                    } else {
                        g.navigate(page.into(), cx);
                    }
                })
            });
        });
        if let Some(window) = web_sys::window() {
            let _ = window.add_event_listener_with_callback("hashchange", listener.as_ref().unchecked_ref());
        }
        // the gallery lives as long as the page
        listener.forget();
    }

    #[cfg(not(target_family = "wasm"))]
    pub fn watch(_: &mut gpui_kit::Context<super::Gallery>) {}
}

/// `f` applied to the gallery, from a handler that gets no event.
fn act(this: &WeakEntity<Gallery>, f: impl Fn(&mut Gallery) + 'static) -> impl Fn(&mut Window, &mut App) + 'static {
    let this = this.clone();
    move |_, cx| {
        this.update(cx, |g, cx| {
            f(g);
            cx.notify();
        })
        .ok();
    }
}

/// Like [`act`], for handlers that report a bool.
fn set_bool(this: &WeakEntity<Gallery>, f: fn(&mut Gallery, bool)) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
    let this = this.clone();
    move |on, _, cx| {
        let on = *on;
        this.update(cx, |g, cx| {
            f(g, on);
            cx.notify();
        })
        .ok();
    }
}

fn output(text: String) -> Div {
    body(text).mt(px(8.)).ml(px(8.)).min_h(px(20.))
}

fn body(text: impl Into<SharedString>) -> Div {
    div().text_size(px(14.)).line_height(px(19.)).child(text.into())
}

impl Render for Gallery {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let search = self.search.clone();
        let views = self.views.get_or_insert_with(|| split::Views::new(&search, cx));
        let (shell, page, layer) = (views.shell(), views.page(&self.page_slot, &self.lifts), views.layer(&self.page_slot));
        let t = cx.winui();
        let inner = div()
            .size_full()
            .relative()
            // an empty press drops text focus, as in WinUI; a focusable target takes it back in bubble
            .capture_any_mouse_down(|_, window, cx| window.blur(cx))
            .text_color(t.color(keys::TEXT_FILL_COLOR_PRIMARY))
            .font_family(t.font_family.clone())
            .child(shell)
            .child(page)
            .child(layer)
            .into_any_element();
        if cfg!(target_family = "wasm") {
            // a browser has no Mica: draw WinUI's fallback for it
            let base = cx.winui().color(keys::SOLID_BACKGROUND_FILL_COLOR_BASE);
            div().size_full().bg(base).child(inner).into_any_element()
        } else {
            inner
        }
    }
}

/// The page transitions to pick from in Settings. Common and Continuum aren't
/// among them: they zoom so far that a page of controls, which can't, would show it.
const TRANSITIONS: [(NavigationTransition, &str); 5] = [
    (NavigationTransition::Entrance, "Entrance"),
    (NavigationTransition::DrillIn, "DrillIn"),
    (NavigationTransition::SlideFromRight, "Slide from Right"),
    (NavigationTransition::SlideFromLeft, "Slide from Left"),
    (NavigationTransition::Suppress, "Suppress"),
];

/// How a sample's content comes in when its SelectorBar moves on.
#[derive(Clone, Copy)]
enum Slide {
    FromRight,
    FromLeft,
}

impl Slide {
    const MS: f32 = 400.;
    const FADE_MS: f32 = 150.;

    /// Offset and opacity `ms` in.
    fn frame(self, ms: f32) -> (f32, f32) {
        let from = match self {
            Self::FromRight => 200.,
            Self::FromLeft => -200.,
        };
        let left = 1. - gpui_kit_winui::visual::cubic_bezier(0.1, 0.9, 0.2, 1., (ms / Self::MS).min(1.));
        (from * left, (ms / Self::FADE_MS).min(1.))
    }
}

/// CopyButton.xaml's storyboard: the glyph shrinks out, a check pops in
/// and holds, then the glyph comes back.
pub(crate) fn copy_glyphs(from: impl Into<SharedString>, size: f32, copied_at: &mut Option<web_time::Instant>, window: &mut Window, cx: &App) -> AnyElement {
    let t = cx.winui();
    let symbol = t.symbol_font();
    let s = copied_at.map_or(f32::MAX, |at| at.elapsed().as_secs_f32());
    if s < 1.433 {
        window.request_animation_frame();
    } else {
        *copied_at = None;
    }
    let ease = |a: f32, b: f32, from: f32, to: f32| {
        let p = ((s - a) / (b - a)).clamp(0., 1.);
        from + (to - from) * gpui_kit_winui::visual::cubic_bezier(0.33, 0., 0.67, 1., p)
    };
    let (link_opacity, link_scale, check_opacity, check_scale) = if s >= 1.433 {
        (1., 1., 0., 1.)
    } else {
        let link_opacity = if s < 1.3 { ease(0., 0.133, 1., 0.) } else { ease(1.3, 1.433, 0., 1.) };
        let link_scale = if s < 1.167 { ease(0., 0.133, 1., 0.273) } else { ease(1.167, 1.2, 0.273, 1.) };
        let check_opacity = if s < 1.167 { ease(0.133, 0.267, 0., 1.) } else { ease(1.167, 1.3, 1., 0.) };
        let check_scale = if s < 0.267 { ease(0., 0.267, 0.385, 1.146) } else { ease(0.267, 0.333, 1.146, 1.) };
        (link_opacity, link_scale, check_opacity, check_scale)
    };
    let glyph = |g: SharedString, opacity: f32, scale: f32| {
        let size = size * scale;
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .opacity(opacity)
            .child(div().font_family(symbol.clone()).text_size(px(size)).line_height(px(size)).child(g))
    };
    div()
        .relative()
        .size(px(size))
        .child(glyph(from.into(), link_opacity, link_scale))
        .child(glyph("\u{e73e}".into(), check_opacity, check_scale))
        .into_any_element()
}

/// `<Flyout Placement="Bottom">`, as the split button samples set it.
fn below<E: IntoElement>(content: impl FnOnce(FlyoutHandle, &mut Window, &mut App) -> E + 'static) -> Flyout {
    Flyout::new(content).placement(FlyoutPlacement::Bottom)
}

impl Gallery {
    /// `build`'s animation in `place`: while it runs, [`split::Layer`] draws it there, so its frames leave the page alone.
    fn lifted(&self, running: bool, place: Div, build: impl Fn() -> AnyElement + 'static) -> Div {
        // on a page that comes or goes it has to move along
        if !running || self.navigating {
            return place.child(build());
        }
        let slot = split::Slot::default();
        let place = place.child(split::placeholder(&slot));
        self.lifts.borrow_mut().push((slot, Box::new(build)));
        place
    }

    /// The title bar and navigation pane, with room left for the page.
    fn render_shell(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        // ControlExample's PhoneLayout (AdaptiveTrigger MinWindowWidth 740)
        self.narrow = window.viewport_size().width < px(740.);
        self.phone = window.viewport_size().width < px(641.);
        let this = cx.entity().downgrade();
        let mut menu = vec![
            NavItem::item("Home", "Home").icon("\u{e80f}"),
            NavItem::item("Fundamentals", "Fundamentals").icon("\u{e8f1}").children(
                [
                    ("XamlResources", "Resources"),
                    ("XamlStyles", "Styles"),
                    ("Binding", "Binding"),
                    ("Templates", "Templates"),
                    ("CustomUserControls", "Custom & User Controls"),
                    ("CustomXamlConditionals", "XAML Conditions"),
                    ("ScratchPad", "Scratch Pad"),
                ]
                .map(|(id, title)| NavItem::item(id, title)),
            ),
            NavItem::item("Design", "Design").icon("\u{eb3c}").children(
                [
                    ("Color", "Color", "\u{e790}"),
                    ("Geometry", "Geometry", "\u{e743}"),
                    ("Iconography", "Iconography", "\u{ed58}"),
                    ("Spacing", "Spacing", "\u{e8b3}"),
                    ("Typography", "Typography", "\u{e8d2}"),
                ]
                .map(|(id, title, glyph)| NavItem::item(id, title).icon(glyph)),
            ),
            NavItem::item("Accessibility", "Accessibility").icon("\u{e776}").children(
                [
                    ("AccessibilityScreenReader", "Screen reader support"),
                    ("AccessibilityKeyboard", "Keyboard support"),
                    ("AccessibilityColorContrast", "Color contrast"),
                ]
                .map(|(id, title)| NavItem::item(id, title)),
            ),
            NavItem::header("Controls"),
            NavItem::item("All", "All").icon("\u{e8a9}"),
        ];
        menu.extend(catalog::GROUPS.iter().map(|g| {
            NavItem::item(g.id, g.title).icon(g.glyph).children(g.items.iter().map(|i| NavItem::item(i.id, i.title)))
        }));

        let suggestions: Vec<SharedString> = match self.search_hits.is_empty() {
            true => vec!["No results found".into()],
            false => self.search_hits.iter().filter_map(|id| home::title(id)).map(Into::into).collect(),
        };
        let search = div().occlude().w_full().max_w(px(580.)).child(
            AutoSuggestBox::new("controls-search", &self.search)
                .query_icon("\u{e721}")
                .suggestions(suggestions)
                .on_text_changed({
                    let this = this.clone();
                    move |text, reason, _, cx| {
                        if reason == TextChangeReason::UserInput {
                            let hits = home::search(text);
                            this.update(cx, |g, cx| {
                                g.search_hits = hits;
                                cx.notify();
                            })
                            .ok();
                        }
                    }
                })
                .on_query_submitted({
                    let this = this.clone();
                    move |q, window, cx| {
                        // on a phone the keyboard would stay over the page
                        window.blur(cx);
                        this.update(cx, |g, cx| {
                            match q.chosen.and_then(|i| g.search_hits.get(i)) {
                                Some(id) => g.navigate((*id).into(), cx),
                                // the "No results found" row
                                None if q.chosen.is_some() => {}
                                None if !q.query.is_empty() => g.navigate(format!("{}{}", home::SEARCH_PAGE, q.query).into(), cx),
                                None => {}
                            }
                        })
                        .ok();
                    }
                })
                .w_full(),
        );

        let can_go_back = self.frame.read(cx).can_go_back();
        let title_bar = TitleBar::new("gpui-kit-winui Gallery")
            .icon(img(logo()).size(px(16.)));
        let title_bar = if !can_go_back { title_bar } else { title_bar.on_back({
                let this = this.clone();
                move |_, cx| {
                    this.update(cx, |g, cx| g.go_back(cx)).ok();
                }
            }) }
            .on_pane_toggle(act(&this, |g| g.pane_open = !g.pane_open))
            .content(search)
            // the placeholder and the search glyph
            .content_min_width(px(240.));

        let nav = NavigationView::new("nav")
            .menu_items(menu)
            .footer_items([NavItem::settings("Settings", "Settings")])
            .selected(Some(self.page.clone()))
            .pane_open(self.pane_open)
            .on_pane_change({
                let this = this.clone();
                move |open, _, cx| {
                    let open = *open;
                    this.update(cx, |g, cx| {
                        g.pane_open = open;
                        cx.notify();
                    })
                    .ok();
                }
            })
            .on_select({
                let this = this.clone();
                move |id, _, cx| {
                    let id = id.clone();
                    this.update(cx, |g, cx| g.navigate(id, cx)).ok();
                }
            })
            .child(split::placeholder(&self.page_slot));

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(title_bar)
            .child(div().flex_1().min_h_0().child(nav))
            .into_any_element()
    }

    /// The page on screen, or the two of a transition.
    fn render_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.narrow = window.viewport_size().width < px(740.);
        self.phone = window.viewport_size().width < px(641.);
        self.lifts.borrow_mut().clear();
        let this = cx.entity().downgrade();
        Frame::new("pages", &self.frame, move |page, _, window, cx| {
            this.update(cx, |g, cx| g.draw(page, window, cx)).unwrap_or_else(|_| gpui_kit::Empty.into_any_element())
        })
        .into_any_element()
    }

    /// A page of the frame: the one on show, or the one that leaves, as it was.
    fn draw(&mut self, page: &SharedString, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.navigating = self.frame.read(cx).is_navigating();
        if *page == self.page {
            return self.page(window, cx);
        }
        let now = (std::mem::replace(&mut self.page, page.clone()), self.entered, self.sample_theme);
        (self.entered, self.sample_theme) = self.left;
        let leaving = self.page(window, cx);
        (self.page, self.entered, self.sample_theme) = now;
        leaving
    }
}

impl Gallery {
    fn page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let id = self.page.clone();
        if id.as_ref() == "Home" {
            return self.home(window, cx);
        }
        if let Some(query) = id.strip_prefix(home::SEARCH_PAGE) {
            return self.search_page(query, cx);
        }
        let item = home::item(&id);
        let (title, description): (SharedString, SharedString) = match item {
            Some(item) => (item.title.into(), item.description.into()),
            None => {
                let title = home::OTHER_PAGES
                    .iter()
                    .find(|(p, _)| *p == id.as_ref())
                    .map(|(_, t)| *t)
                    .or_else(|| home::section_title(&id))
                    .unwrap_or(id.as_ref());
                let description = if id.as_ref() == "Iconography" { ICONOGRAPHY } else { "" };
                (SharedString::from(title.to_string()), description.into())
            }
        };
        let theme = self.sample_theme.map(|theme| theme.enter(cx));
        let samples = match id.as_ref() {
            "Button" => self.button_samples(cx),
            "DropDownButton" => self.drop_down_samples(cx),
            "HyperlinkButton" => self.hyperlink_samples(cx),
            "RepeatButton" => self.repeat_samples(cx),
            "SplitButton" => self.split_samples(cx),
            "ToggleSplitButton" => self.toggle_split_samples(cx),
            "Slider" => self.slider_samples(cx),
            "RatingControl" => self.rating_samples(cx),
            "ColorPicker" => self.color_picker_samples(cx),
            "ToggleButton" => self.toggle_button_samples(cx),
            "CheckBox" => self.checkbox_samples(cx),
            "RadioButton" => self.radio_samples(cx),
            "ToggleSwitch" => self.switch_samples(cx),
            "TextBox" => self.text_box_samples(cx),
            "ComboBox" => self.combo_samples(cx),
            "ListView" => self.list_view_samples(cx),
            "GridView" => self.grid_view_samples(cx),
            "ItemsView" => self.items_view_samples(cx),
            "TreeView" => self.tree_view_samples(cx),
            "FlipView" => self.flip_view_samples(cx),
            "ItemsRepeater" => self.items_repeater_samples(cx),
            "PullToRefresh" => self.pull_to_refresh_samples(cx),
            "NumberBox" => self.number_box_samples(cx),
            "ProgressRing" => self.progress_ring_samples(cx),
            "Flyout" => self.flyout_samples(cx),
            "MenuFlyout" => self.menu_flyout_samples(window, cx),
            "Expander" => self.expander_samples(cx),
            "ScrollViewer" => self.scroll_viewer_samples(cx),
            "NavigationView" => self.navigation_view_samples(cx),
            "TitleBar" => self.title_bar_samples(cx),
            "InfoBadge" => self.info_badge_samples(cx),
            "InfoBar" => self.info_bar_samples(cx),
            "ProgressBar" => self.progress_bar_samples(cx),
            "PersonPicture" => self.person_picture_samples(cx),
            "PipsPager" => self.pips_pager_samples(cx),
            "BreadcrumbBar" => self.breadcrumb_bar_samples(cx),
            "SelectorBar" => self.selector_bar_samples(window, cx),
            "AppBarButton" => self.app_bar_button_samples(cx),
            "AppBarToggleButton" => self.app_bar_toggle_button_samples(cx),
            "AppBarSeparator" => self.app_bar_separator_samples(cx),
            "ContentDialog" => self.content_dialog_samples(window, cx),
            "TeachingTip" => self.teaching_tip_samples(window, cx),
            "TabView" => self.tab_view_samples(window, cx),
            "CommandBar" => self.command_bar_samples(window, cx),
            "CommandBarFlyout" => self.command_bar_flyout_samples(window, cx),
            "MenuBar" => self.menu_bar_samples(window, cx),
            "PasswordBox" => self.password_box_samples(window, cx),
            "AutoSuggestBox" => self.auto_suggest_box_samples(window, cx),
            "ToolTip" => self.tool_tip_samples(window, cx),
            "CalendarView" => self.calendar_view_samples(window, cx),
            "CalendarDatePicker" => self.calendar_date_picker_samples(window, cx),
            "DatePicker" => self.date_picker_samples(window, cx),
            "TimePicker" => self.time_picker_samples(window, cx),
            "SplitView" => self.split_view_samples(window, cx),
            "PagerControl" => self.pager_control_samples(window, cx),
            "SwipeControl" => self.swipe_control_samples(window, cx),
            "Pivot" => self.pivot_samples(window, cx),
            "Popup" => self.popup_samples(window, cx),
            "Border" => self.border_samples(window, cx),
            "Canvas" => self.canvas_samples(window, cx),
            "Grid" => self.grid_samples(window, cx),
            "StackPanel" => self.stack_panel_samples(window, cx),
            "RelativePanel" => self.relative_panel_samples(window, cx),
            "VariableSizedWrapGrid" => self.variable_sized_wrap_grid_samples(window, cx),
            "WrapPanel" => self.wrap_panel_samples(window, cx),
            "LayoutPanel" => self.layout_panel_samples(window, cx),
            "Viewbox" => self.viewbox_samples(window, cx),
            "TextBlock" => self.text_block_samples(window, cx),
            "RichTextBlock" => self.rich_text_block_samples(window, cx),
            "Image" => self.image_samples(window, cx),
            "IconElement" => self.icon_element_samples(window, cx),
            "Line" => self.line_samples(window, cx),
            "Shape" => self.shape_samples(window, cx),
            "EasingFunction" => self.easing_function_samples(window, cx),
            "CompactSizing" => self.compact_sizing_samples(window, cx),
            "TableView" => self.table_view_samples(window, cx),
            "Chart" => self.chart_samples(window, cx),
            "ScrollView" => self.scroll_view_samples(window, cx),
            "AnnotatedScrollBar" => self.annotated_scroll_bar_samples(window, cx),
            "SemanticZoom" => self.semantic_zoom_samples(window, cx),
            "RichEditBox" => self.rich_edit_box_samples(window, cx),
            "AppWindow" => self.app_window_samples(window, cx),
            "AppWindowTitleBar" => self.app_window_title_bar_samples(window, cx),
            "Windowing" => self.windowing_samples(window, cx),
            "AppNotification" => self.app_notification_samples(window, cx),
            "BadgeNotificationManager" => self.badge_notification_samples(window, cx),
            "JumpList" => self.jump_list_samples(window, cx),
            "Clipboard" => self.clipboard_samples(window, cx),
            "StoragePickers" => self.storage_pickers_samples(window, cx),
            "SystemBackdrops" => self.system_backdrops_samples(window, cx),
            "PageTransition" => self.page_transition_samples(window, cx),
            "ThemeTransition" => self.theme_transition_samples(cx),
            "ImplicitTransition" => self.implicit_transition_samples(window, cx),
            "ConnectedAnimation" => self.connected_animation_samples(window, cx),
            "ParallaxView" => self.parallax_view_samples(cx),
            "Color" => self.color_samples(window, cx),
            "Geometry" => self.geometry_samples(cx),
            "Iconography" => self.iconography_samples(window, cx),
            "Spacing" => self.spacing_samples(cx),
            "Typography" => self.typography_samples(cx),
            "Settings" => self.settings(cx),
            "All" => self.all_controls(cx),
            other if home::section_title(other).is_some() => self.section_page(other, cx),
            other => vec![self.not_built(more_pages::unsupported(other), cx)],
        };
        drop(theme);
        let is_control = item.is_some();
        let header = self.page_header(title, is_control, window, cx);
        let description = (!description.is_empty()).then(|| {
            div().text_size(px(14.)).line_height(px(19.)).max_w(px(1064.)).mt(px(4.)).mr(px(24.)).child(description)
        });
        // these scroll parts of themselves (PageScrollBehaviorHelper.SuppressHostScrolling)
        if matches!(id.as_ref(), "Color" | "Iconography") {
            return div()
                .size_full()
                .flex()
                .flex_col()
                .child(header)
                .children(description.map(|d| d.flex_none().ml(self.gutter())))
                .children(samples)
                .into_any_element();
        }

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(
                ScrollViewer::new(SharedString::from(format!("page-{id}"))).flex_1().min_h_0().child(
                    div()
                        .relative()
                        .flex()
                        .flex_col()
                        // first, so the samples measure their place from this frame's top
                        .child({
                            let origin = self.page_origin.clone();
                            gpui_kit::canvas(move |bounds, _, _| origin.set(bounds.origin.y.as_f32()), |_, _, _, _| {})
                                .absolute()
                                .inset_0()
                        })
                        .px(self.gutter())
                        .pb(self.gutter())
                        .children(description)
                        .children(samples),
                ),
            )
            .into_any_element()
    }

    fn gutter(&self) -> Pixels {
        px(if self.phone { 16. } else { 36. })
    }

    /// WinUI-Gallery's PageHeader: title with an API-details button, then
    /// Documentation/Source drop-downs and theme, copy-link and favourite.
    fn page_header(&mut self, title: SharedString, is_control: bool, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let copy_glyphs = copy_glyphs("\u{e71b}", 16., &mut self.copied_at, window, cx);
        let t = cx.winui();
        let symbol = t.symbol_font();
        let accent_text = t.color(keys::ACCENT_TEXT_FILL_COLOR_PRIMARY_BRUSH);
        let divider = t.color(keys::DIVIDER_STROKE_COLOR_DEFAULT);
        let dark = self.sample_theme.map_or(t.is_dark(), |theme| theme == ThemeVariant::Dark);
        let glyph = |g: &'static str| div().font_family(symbol.clone()).text_size(px(16.)).line_height(px(16.)).child(g);
        let this = cx.entity().downgrade();
        let favourite = self.favourites.contains(&self.page);
        let page = self.page.clone();
        let phone = self.phone;
        // a phone has no room for the drop-down labels: icons, named by tooltips
        let labelled = |b: Button, label: &'static str, phone: bool| if phone { b.tooltip(label) } else { b.label(label) };
        let documented = is_control || home::DESIGN.contains(&page.as_ref());
        // SettingsPage centres its header and cards in a 1064 column
        let centred = self.page == "Settings";
        div()
            .flex_none()
            .mt(px(if self.phone { 12. } else { 24. }))
            .mx(self.gutter())
            .when(centred, |d| d.flex().flex_col().items_center())
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(px(4.))
                    .when(centred, |d| d.w_full().max_w(px(1064.)))
                    .child(div().min_w_0().text_size(px(28.)).line_height(px(36.)).font_weight(FontWeight::SEMIBOLD).child(title))
                    .when(is_control, |d| {
                        d.child(Button::new("api-details").subtle().flex_none().p(px(4.)).mb(px(3.)).tooltip("API details").flyout(api_details(&page)).child(
                                div()
                                    .font_family(symbol.clone())
                                    .text_size(px(14.))
                                    .line_height(px(14.))
                                    .text_color(accent_text)
                                    .child("\u{e946}"),
                            ))
                    }),
            )
            .when(documented, |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .my(px(12.))
                        .child(
                            div()
                                .flex()
                                .flex_1()
                                .gap(px(4.))
                                .child(labelled(Button::new("docs").icon("\u{e8a5}"), "Documentation", phone).drop_down().flyout(docs_menu(&page)))
                                .when(home::is_built(&page), |d| {
                                    d.child(labelled(Button::new("source").icon("\u{e943}"), "Source", phone).drop_down().flyout(source_menu(&page)))
                                }),
                        )
                        // it themes the samples, so a page without any has none
                        .when(home::is_built(&page), |d| {
                            d.child(Button::new("page-theme")
                                    .h(px(32.))
                                    .tooltip("Toggle theme")
                                    .mr(px(4.))
                                    .child(glyph("\u{e793}"))
                                    .on_click({
                                        let this = this.clone();
                                        move |_, _, cx| {
                                            let next = if dark { ThemeVariant::Light } else { ThemeVariant::Dark };
                                            this.update(cx, |g, cx| {
                                                g.sample_theme = Some(next);
                                                cx.notify();
                                            })
                                            .ok();
                                        }
                                    }))
                            .child(div().w(px(1.)).h(px(20.)).mx(px(2.)).bg(divider))
                        })
                        .child(Button::new("copy-link")
                                .h(px(32.))
                                .mx(px(4.))
                                .px(px(11.))
                                .tooltip("Copy link")
                                .child(copy_glyphs)
                                .on_click({
                                    let this = this.clone();
                                    let page = page.clone();
                                    move |_, _, cx| {
                                        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(format!("{SITE}#{page}")));
                                        this.update(cx, |g, cx| {
                                            g.copied_at = Some(web_time::Instant::now());
                                            cx.notify();
                                        })
                                        .ok();
                                    }
                                }))
                        .child(ToggleButton::new("favourite")
                                .h(px(32.))
                                .ml(px(4.))
                                .checked(favourite)
                                .child(glyph(if favourite { "\u{e735}" } else { "\u{e734}" }))
                                .on_click(move |on, _, cx| {
                                    let (on, page) = (*on, page.clone());
                                    this.update(cx, |g, cx| {
                                        if on {
                                            g.favourites.push(page);
                                        } else {
                                            g.favourites.retain(|p| *p != page);
                                        }
                                        cx.notify();
                                    })
                                    .ok();
                                })),
                )
            })
            .into_any_element()
    }

    /// WinUI-Gallery's ControlExample: header, example card with optional
    /// output and options, and a "Source code" expander.
    fn example(
        &self,
        key: &'static str,
        sample: Sample,
        example: impl IntoElement,
        output: Option<AnyElement>,
        options: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = cx.winui();
        let display = t.color(keys::SOLID_BACKGROUND_FILL_COLOR_BASE);
        let card = t.color(keys::CARD_BACKGROUND_FILL_COLOR_DEFAULT);
        let stroke = t.color(keys::CARD_STROKE_COLOR_DEFAULT);
        let divider = t.color(keys::DIVIDER_STROKE_COLOR_DEFAULT);
        // the page's theme button leaves the source code alone
        let t = WinUiTheme::app(cx);
        let accent = t.color(keys::ACCENT_FILL_COLOR_DEFAULT_BRUSH);
        let code_bg = t.color(keys::CARD_BACKGROUND_FILL_COLOR_SECONDARY);
        let rust = !self.xaml_tab.get(key).copied().unwrap_or(false) && !sample.rust.is_empty();
        let code = if rust { sample.rust.clone() } else { sample.xaml.clone() };
        let dark = t.is_dark();
        let narrow = self.narrow;
        let this = cx.entity().downgrade();

        let tab = |label: &'static str, selected: bool, to_xaml: bool| {
            let this = this.clone();
            div()
                .id(SharedString::from(format!("{key}-{label}")))
                .relative()
                .px(px(12.))
                .py(px(10.))
                .text_size(px(14.))
                .line_height(px(19.))
                .when(selected, |d| d.font_weight(FontWeight::SEMIBOLD))
                .child(label)
                .when(selected, |d| {
                    d.child(
                        div()
                            .absolute()
                            .bottom(px(2.))
                            .left_0()
                            .right_0()
                            .flex()
                            .justify_center()
                            .child(div().w(px(16.)).h(px(3.)).rounded(px(2.)).bg(accent)),
                    )
                })
                .on_click(move |_, _, cx| {
                    this.update(cx, |g, cx| {
                        if g.xaml_tab.get(key).copied().unwrap_or(false) != to_xaml {
                            g.code_shown.insert(key, web_time::Instant::now());
                        }
                        g.xaml_tab.insert(key, to_xaml);
                        cx.notify();
                    })
                    .ok();
                })
        };

        // ControlExample.ShowTransitions: drops in from 24px over 400ms, fades in over 200ms
        let shown = self.code_shown.get(key).map_or(1., |at| at.elapsed().as_secs_f32());
        let ease = |ms: f32| gpui_kit_winui::visual::cubic_bezier(0.1, 0.9, 0.2, 1., (shown * 1000. / ms).min(1.));
        let (drop, alpha) = (24. * (1. - ease(400.)), ease(200.));
        let shown_this = this.clone();
        let source = Expander::new(SharedString::from(format!("{key}-source")))
            .on_toggle(move |open, _, cx| {
                if *open {
                    shown_this.update(cx, |g, _| {
                        g.code_shown.insert(key, web_time::Instant::now());
                    }).ok();
                }
            })
            .header(body("Source code"))
            .corners(Corners { top_left: px(0.), top_right: px(0.), bottom_left: px(8.), bottom_right: px(8.) })
            .content_background(code_bg)
            .content_padding(px(0.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex()
                            .ml(px(4.))
                            .when(!sample.rust.is_empty(), |d| d.child(tab("Rust", rust, false)))
                            .child(tab("XAML", !rust, true)),
                    )
                    .child(
                        div()
                            .relative()
                            .top(px(drop))
                            .opacity(alpha)
                            .when(shown < 0.4, |d| {
                                d.child(gpui_kit::canvas(|_, window, _| window.request_animation_frame(), |_, _, _, _| {}).absolute().size_0())
                            })
                            .font_family(family("Cascadia Mono"))
                            .text_size(px(14.))
                            .line_height(px(20.))
                            // long lines scroll sideways, as in the gallery's code presenter
                            .child(
                                ScrollViewer::new(SharedString::from(format!("code-{key}"))).horizontal(true).vertical(false).flex().child(
                                    div().flex_none().px(px(16.)).pb(px(16.)).children(highlight::lines(&code, rust, dark).into_iter().map(
                                        |(line, runs)| {
                                            let (line, runs) =
                                                if line.is_empty() { (" ".to_string(), Vec::new()) } else { (line, runs) };
                                            let runs = runs.into_iter().map(|(r, color)| {
                                                (r, HighlightStyle { color: Some(color), ..Default::default() })
                                            });
                                            div().whitespace_nowrap().child(zoom::text(line, runs))
                                        },
                                    )),
                                ),
                            ),
                    ),
            );

        let card = div()
            .flex()
            .flex_col()
            .mt(px(16.))
            .child(
                div()
                    .my(px(12.))
                    .text_size(px(14.))
                    .line_height(px(19.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(sample.header),
            )
            .child(RequestedTheme::new(
                self.sample_theme,
                div()
                    .flex()
                    .when(narrow, |d| d.flex_wrap())
                    .rounded_tl(px(8.))
                    .rounded_tr(px(8.))
                    .bg(display)
                    .border_1()
                    .border_color(stroke)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .items_start()
                            .justify_center()
                            .p(px(12.))
                            .child(example),
                    )
                    .children(output.map(|o| {
                        div()
                            .flex_none()
                            .max_w(px(320.))
                            .mt(px(12.))
                            .mr(px(12.))
                            .mb(px(12.))
                            .p(px(16.))
                            .rounded(px(8.))
                            .bg(display)
                            .child(body("Output:"))
                            .child(o)
                    }))
                    .children(options.map(|o| {
                        let pane = div().flex_none().p(px(16.)).bg(card).border_color(divider);
                        if narrow {
                            pane.w_full().mt(px(24.)).border_t_1().child(o)
                        } else {
                            pane.when(!sample.wide_options, |d| d.max_w(px(320.))).rounded_tr(px(7.)).border_l_1().child(o)
                        }
                    })),
            ))
            .child(source);
        // a sample's place is kept per page: a revisited page starts where it is
        if *self.places_page.borrow() != self.page {
            self.places.borrow_mut().clear();
            *self.places_page.borrow_mut() = self.page.clone();
        }
        let place = self.places.borrow_mut().entry(key).or_default().clone();
        Reposition::new(SharedString::from(format!("{key}-place")), place, self.page_origin.clone(), card).into_any_element()
    }

    fn button_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let disabled = if self.button_disabled { "IsEnabled=\"False\" " } else { "" };
        let clicked = act(&this, |g| g.button_output = Some("You clicked: Button1".into()));
        let simple = self.example(
            "button-simple",
            sample(include_str!("../samples/ButtonSimple.txt"), &[("IsEnabled", disabled.into())]),
            Button::new("Button1")
                .label("Standard XAML button")
                .disabled(self.button_disabled)
                .on_click(move |_, w, cx| clicked(w, cx)),
            Some(body(self.button_output.clone().unwrap_or_default()).into_any_element()),
            Some(
                Checkbox::new("DisableButton1")
                    .label("Disable button")
                    .checked(self.button_disabled)
                    .on_click(set_bool(&this, |g, on| g.button_disabled = on))
                    .into_any_element(),
            ),
            cx,
        );
        let clicked2 = act(&this, |g| g.button2_output = Some("You clicked: Button2".into()));
        let slices = Arc::new(Image::from_bytes(ImageFormat::Png, include_bytes!("../assets/Slices.png").to_vec()));
        let image = self.example(
            "button-image",
            sample(include_str!("../samples/ButtonWithImage.txt"), &[]),
            Button::new("Button2")
                .accessibility_label("Pie")
                .w(px(50.))
                .h(px(50.))
                // Stretch="Uniform" inside the padding: 28 wide, so 28 square
                .child(img(slices).size(px(28.)))
                .on_click(move |_, w, cx| clicked2(w, cx)),
            Some(body(self.button2_output.clone().unwrap_or_default()).into_any_element()),
            None,
            cx,
        );
        let styles = self.example(
            "button-styles",
            sample(include_str!("../samples/ButtonBuiltInStyles.txt"), &[]),
            div()
                .flex()
                .gap(px(16.))
                .child(Button::new("accent-style").label("Accent style button").accent())
                .child(Button::new("subtle-style").label("Subtle style button").subtle()),
            None,
            None,
            cx,
        );
        // a wrapping button: its TextBlock wraps whole words inside MaxWidth 240
        let wrapping_button = |id: &'static str, text: &'static str| {
            Button::new(id).max_w(px(240.)).child(div().whitespace_normal().text_center().child(text))
        };
        let wrapping = self.example(
            "button-wrapping",
            sample(include_str!("../samples/ButtonWrapping.txt"), &[]),
            div()
                .w_full()
                .flex()
                .flex_col()
                .child(body("The following buttons' content may get clipped if we don't pay careful attention to their layout containers.").mb(px(8.)))
                .child(body("One option to mitigate clipped content is to place Buttons underneath each other, allowing for more space to grow horizontally:").mb(px(8.)))
                .child(Button::new("wrap-long-1").label("This is some text that is too long and will get cut off").w_full().mb(px(5.)))
                .child(Button::new("wrap-long-2").label("This is another text that would result in being cut off").w_full())
                .child(body("Another option is to explicitly wrap the Button's content").my(px(8.)))
                .child(
                    div()
                        .flex()
                        .justify_center()
                        .child(wrapping_button("wrap-1", "This is some text that is too long and will get cut off without wrapping").mr(px(8.)))
                        .child(wrapping_button("wrap-2", "This is another text that would result in being cut off without wrapping")),
                ),
            None,
            None,
            cx,
        );
        vec![simple, image, styles, wrapping]
    }

    fn drop_down_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let simple = self.example(
            "drop-down-simple",
            sample(include_str!("../samples/DropDownButtonSimple.txt"), &[]),
            Button::new("drop-down-email").label("Email").drop_down().flyout(
                MenuFlyout::new().placement(FlyoutPlacement::BottomEdgeAlignedLeft).items(["Send", "Reply", "Reply All"].map(MenuFlyoutItem::new)),
            ),
            None,
            None,
            cx,
        );
        let symbol = cx.winui().symbol_font();
        let icons = self.example(
            "drop-down-icons",
            sample(include_str!("../samples/DropDownButtonIcon.txt"), &[]),
            Button::new("drop-down-icons-email")
                .child(div().font_family(symbol).text_size(px(20.)).line_height(px(20.)).child("\u{e715}"))
                .accessibility_label("Email")
                .drop_down()
                .flyout(MenuFlyout::new().placement(FlyoutPlacement::BottomEdgeAlignedLeft).items(
                    [("Send", "\u{e725}"), ("Reply", "\u{e8ca}"), ("Reply All", "\u{e8c2}")]
                        .map(|(text, glyph)| MenuFlyoutItem::new(text).icon(glyph)),
                )),
            None,
            None,
            cx,
        );
        vec![simple, icons]
    }

    fn hyperlink_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let disabled = if self.hyperlink_disabled { "IsEnabled=\"False\" " } else { "" };
        let navigate = self.example(
            "hyperlink-navigate",
            sample(include_str!("../samples/HyperlinkButtonNavigate.txt"), &[("IsEnabled", disabled.into())]),
            Button::new("Control1")
                .label("Microsoft home page")
                .hyperlink()
                .navigate_uri("https://www.microsoft.com")
                .disabled(self.hyperlink_disabled),
            None,
            Some(
                Checkbox::new("DisableControl1")
                    .label("Disable hyperlink button")
                    .checked(self.hyperlink_disabled)
                    .on_click(set_bool(&this, |g, on| g.hyperlink_disabled = on))
                    .into_any_element(),
            ),
            cx,
        );
        let go = this.clone();
        let click = self.example(
            "hyperlink-click",
            sample(include_str!("../samples/HyperlinkButtonClick.txt"), &[]),
            Button::new("Control2").label("Go to ToggleButton").hyperlink().on_click(move |_, _, cx| {
                go.update(cx, |g, cx| g.navigate("ToggleButton".into(), cx)).ok();
            }),
            None,
            None,
            cx,
        );
        vec![navigate, click]
    }

    fn repeat_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let disabled = if self.repeat_disabled { "IsEnabled=\"False\" " } else { "" };
        let clicks = self.repeat_clicks;
        let simple = self.example(
            "repeat-simple",
            sample(include_str!("../samples/RepeatButtonSimple.txt"), &[("IsEnabled", disabled.into())]),
            div()
                .flex()
                .items_center()
                .child(
                    RepeatButton::new("RepeatButton1")
                        .label("Click and hold")
                        .disabled(self.repeat_disabled)
                        .on_click(act(&this, |g| g.repeat_clicks += 1)),
                )
                .when(clicks > 0, |d| d.child(body(format!("Number of clicks: {clicks}")).ml(px(8.)))),
            None,
            Some(
                Checkbox::new("DisableRepeat1")
                    .label("Disable RepeatButton")
                    .checked(self.repeat_disabled)
                    .on_click(set_bool(&this, |g, on| g.repeat_disabled = on))
                    .into_any_element(),
            ),
            cx,
        );
        vec![simple]
    }

    /// SplitButtonPage's first flyout: a GridView of swatches, three to a
    /// row, that sets the colour and closes the flyout.
    fn swatches(this: &WeakEntity<Gallery>, handle: FlyoutHandle) -> Div {
        div().flex().flex_wrap().w(px(3. * 36.)).children(SWATCHES.iter().map(|&(name, rgb_value)| {
            let this = this.clone();
            let handle = handle.clone();
            div()
                .id(name)
                .m(px(2.))
                .size(px(32.))
                .rounded(px(4.))
                .bg(rgb(rgb_value))
                .on_click(move |_, _, cx| {
                    this.update(cx, |g, cx| {
                        g.split_colour = rgb_value;
                        cx.notify();
                    })
                    .ok();
                    handle.hide(cx);
                })
        }))
    }

    /// The RichEditBox in the options column of both split button pages.
    fn rich_edit_box(state: &Entity<TextareaState>, colour: Option<u32>) -> AnyElement {
        TextBox::multi_line(state)
            .when_some(colour, |t, c| t.override_part(None, "ContentElement", "Foreground", Override::Color(rgb(c).into())))
            .w(px(240.))
            .min_h(px(96.))
            .into_any_element()
    }

    fn split_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let picker_this = this.clone();
        let colour = self.example(
            "split-colour",
            sample(include_str!("../samples/SplitButtonColorPicker.txt"), &[]),
            div().flex_1().child(
                SplitButton::new("myColorButton")
                    .accessibility_label("Font color")
                    .override_part(None, gpui_kit_winui::templates::CONTROL, "Padding", Override::Number(0.))
                    .child(div().size(px(32.)).rounded_l(px(4.)).bg(rgb(self.split_colour)))
                    .flyout(below(move |handle, _, _| Self::swatches(&picker_this, handle))),
            ),
            None,
            Some(Self::rich_edit_box(&self.split_text, Some(self.split_colour))),
            cx,
        );
        let text = self.example(
            "split-text",
            sample(include_str!("../samples/SplitButtonText.txt"), &[]),
            div().flex_1().child(
                SplitButton::new("myColorButtonReveal")
                    .accessibility_label("Font color with text")
                    .override_part(None, gpui_kit_winui::templates::CONTROL, "Padding", Override::Number(5.))
                    .child("Choose color")
                    .flyout(below(move |handle, _, _| {
                        let swatches = SWATCHES.iter().copied().chain([("Black", 0x000000)]);
                        div().flex().flex_wrap().w(px(3. * 44.)).children(swatches.map(|(name, rgb_value)| {
                            let handle = handle.clone();
                            Button::new(SharedString::from(format!("reveal-{name}")))
                                .accessibility_label(name)
                                .override_part(None, gpui_kit_winui::templates::CONTROL, "Padding", Override::Number(0.))
                                .m(px(6.))
                                .child(div().size(px(32.)).rounded(px(4.)).bg(rgb(rgb_value)))
                                .on_click(move |_, _, cx| handle.hide(cx))
                        }))
                    })),
            ),
            None,
            None,
            cx,
        );
        vec![colour, text]
    }

    fn toggle_split_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let symbol = cx.winui().symbol_font();
        let icon = move |glyph: &'static str| {
            div().font_family(symbol.clone()).text_size(px(20.)).line_height(px(20.)).child(glyph)
        };
        let pick = this.clone();
        let toggle = this.clone();
        let flyout_icon = icon.clone();
        let list = self.example(
            "toggle-split-list",
            sample(include_str!("../samples/ToggleSplitButtonBulletList.txt"), &[]),
            div().flex_1().child(
                ToggleSplitButton::new("myListButton")
                    .accessibility_label(if self.list_symbol == SYMBOL_LIST { "Bullets" } else { "Roman Numerals" })
                    .checked(self.list_checked)
                    .on_click(move |on, window, cx| {
                        let on = *on;
                        toggle.update(cx, |g, cx| {
                            g.list_checked = on;
                            g.apply_list(window, cx);
                        })
                        .ok();
                    })
                    .child(icon(self.list_symbol))
                    .flyout(below(move |handle, _, _| {
                        div().flex().children([("Bulleted list", SYMBOL_LIST), ("Roman numerals list", SYMBOL_BULLETS)].map(
                            |(name, glyph)| {
                                let pick = pick.clone();
                                let handle = handle.clone();
                                Button::new(name)
                                    .accessibility_label(name)
                                    .override_part(None, gpui_kit_winui::templates::CONTROL, "Padding", Override::Number(4.))
                                    .m(px(6.))
                                    .child(flyout_icon(glyph))
                                    .on_click(move |_, window, cx| {
                                        pick.update(cx, |g, cx| {
                                            g.list_symbol = glyph;
                                            g.list_checked = true;
                                            g.apply_list(window, cx);
                                        })
                                        .ok();
                                        handle.hide(cx);
                                    })
                            },
                        ))
                    })),
            ),
            None,
            Some(Self::rich_edit_box(&self.list_text, None)),
            cx,
        );
        vec![list]
    }

    /// The RichEditBox's paragraphs as a bulleted or Roman-numeral list, or
    /// plain when the ToggleSplitButton is off.
    fn apply_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let marker = self.list_checked.then_some(self.list_symbol);
        let text = self.list_text.read(cx).value();
        let lines: Vec<String> = text
            .split('\n')
            .enumerate()
            .map(|(i, line)| {
                let plain = line.split_once('\t').map_or(line, |(head, rest)| {
                    let is_marker = head == "\u{2022}" || head.strip_suffix('.').is_some_and(|n| !n.is_empty() && n.chars().all(|c| "IVXLC".contains(c)));
                    if is_marker { rest } else { line }
                });
                match marker {
                    Some(SYMBOL_LIST) => format!("\u{2022}\t{plain}"),
                    Some(_) => format!("{}.\t{plain}", roman(i + 1)),
                    None => plain.to_string(),
                }
            })
            .collect();
        self.list_text.update(cx, |s, cx| s.set_value(lines.join("\n"), window, cx));
        cx.notify();
    }

    fn slider_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let value = |s: &Entity<SliderState>, cx: &App| format!("{}", s.read(cx).value().end());
        let [s1, s2, s3, s4] = self.sliders.clone();
        let simple = self.example(
            "slider-simple",
            sample(include_str!("../samples/SliderSimple.txt"), &[]),
            div().flex_1().child(Slider::new("Slider1", &s1).accessibility_label("Simple example").w(px(200.))),
            Some(body(value(&s1, cx)).into_any_element()),
            None,
            cx,
        );
        let [min, max, step, small] = self.slider_options.clone();
        let option = |n: &Entity<NumberBoxState>, cx: &App| format!("{}", n.read(cx).value());
        let row = |label: &'static str, id: &'static str, n: &Entity<NumberBoxState>, first: bool| {
            div()
                .flex()
                .items_start()
                .child(body(label).when(!first, |d| d.mt(px(7.))).min_w(px(100.)))
                .child(div().ml(px(10.)).mt(px(if first { -5. } else { 5. })).min_w(px(80.)).child(NumberBox::new(id, n)))
        };
        let range = self.example(
            "slider-range",
            sample(
                include_str!("../samples/SliderRange.txt"),
                &[
                    ("MinimumValue", option(&min, cx)),
                    ("MaximumValue", option(&max, cx)),
                    ("StepFrequencyValue", option(&step, cx)),
                    ("SmallChangeValue", option(&small, cx)),
                    ("Value", value(&s2, cx)),
                ],
            ),
            Slider::new("Slider2", &s2).header("Control header").w(px(200.)).mr(px(10.)),
            Some(body(value(&s2, cx)).into_any_element()),
            Some(
                div()
                    .flex()
                    .flex_col()
                    .child(row("Minimum:", "MinimumValue", &min, true))
                    .child(row("Maximum:", "MaximumValue", &max, false))
                    .child(row("StepFrequency:", "StepFrequencyValue", &step, false))
                    .child(row("SmallChange:", "SmallChangeValue", &small, false))
                    .into_any_element(),
            ),
            cx,
        );
        let snaps = ["StepValues", "Ticks"].iter().enumerate().map(|(i, name)| {
            let this = this.clone();
            RadioButton::new(SharedString::from(format!("snaps-{i}")))
                .label(*name)
                .checked(self.snap_to_ticks == (i == 1))
                .on_click(move |window, cx| {
                    this.update(cx, |g, cx| {
                        g.snap_to_ticks = i == 1;
                        let step = if i == 1 { 20. } else { 1. };
                        g.sliders[2].update(cx, |s, cx| s.set_step(step, window, cx));
                        cx.notify();
                    })
                    .ok();
                })
        });
        let ticks = self.example(
            "slider-ticks",
            sample(
                include_str!("../samples/SliderTicks.txt"),
                &[("SnapsTo", if self.snap_to_ticks { "Ticks" } else { "StepValues" }.into())],
            ),
            div().flex_1().child(
                Slider::new("Slider3", &s3)
                    .accessibility_label("Example with ticks")
                    .ticks(20., TickPlacement::Outside)
                    .w(px(290.)),
            ),
            Some(body(value(&s3, cx)).into_any_element()),
            Some(div().flex().flex_col().child(body("Snaps to:").mb(px(8.))).children(snaps).into_any_element()),
            cx,
        );
        let vertical = self.example(
            "slider-vertical",
            sample(include_str!("../samples/SliderVertical.txt"), &[]),
            Slider::new("Slider4", &s4)
                .accessibility_label("Vertical example")
                .vertical()
                .ticks(10., TickPlacement::Outside)
                .w(px(100.))
                .h(px(100.)),
            Some(body(value(&s4, cx)).into_any_element()),
            None,
            cx,
        );
        vec![simple, range, ticks, vertical]
    }

    fn rating_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let flag = |on: bool| if on { "True" } else { "False" };
        let set_rating = this.clone();
        let simple = self.example(
            "rating-simple",
            sample(
                include_str!("../samples/RatingControlSimple.txt"),
                &[
                    ("IsClearEnabled", flag(self.rating_clear).into()),
                    ("IsReadOnly", flag(self.rating_read_only).into()),
                    ("Caption", self.rating_caption.into()),
                ],
            ),
            div().flex_1().child(
                RatingControl::new("RatingControl1")
                    .caption(self.rating_caption)
                    .value(self.rating)
                    .clear_enabled(self.rating_clear)
                    .read_only(self.rating_read_only)
                    .on_change(move |v, _, cx| {
                        let v = *v;
                        set_rating
                            .update(cx, |g, cx| {
                                g.rating = v;
                                g.rating_caption = "Your rating";
                                cx.notify();
                            })
                            .ok();
                    }),
            ),
            Some(
                body(self.rating.map_or("-1".to_string(), |v| v.to_string()))
                    .font_weight(FontWeight::BOLD)
                    .into_any_element(),
            ),
            Some(
                div()
                    .w(px(220.))
                    .flex()
                    .flex_col()
                    .child(
                        Checkbox::new("clearEnabledCheck")
                            .label("IsClearEnabled")
                            .checked(self.rating_clear)
                            .on_click(set_bool(&this, |g, on| g.rating_clear = on)),
                    )
                    .child(body("Swipe left or click again to clear your rating."))
                    .child(
                        Checkbox::new("readOnlyCheck")
                            .label("IsReadOnly")
                            .checked(self.rating_read_only)
                            .on_click(set_bool(&this, |g, on| g.rating_read_only = on))
                            .mt(px(12.)),
                    )
                    .into_any_element(),
            ),
            cx,
        );
        let placeholder = self.placeholder.read(cx).value().end();
        let with_placeholder = self.example(
            "rating-placeholder",
            sample(include_str!("../samples/RatingControlPlaceholder.txt"), &[("Slider", placeholder.to_string())]),
            div().flex_1().child(RatingControl::new("RatingControl2").placeholder_value(Some(placeholder))),
            None,
            Some(
                div()
                    .w(px(220.))
                    .child(Slider::new("slider", &self.placeholder).header("PlaceholderValue"))
                    .into_any_element(),
            ),
            cx,
        );
        vec![simple, with_placeholder]
    }

    fn color_picker_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let flags = self.color_flags;
        const NAMES: [&str; 7] = [
            "IsMoreButtonVisible",
            "IsColorSliderVisible",
            "IsColorChannelTextInputVisible",
            "IsHexInputVisible",
            "IsAlphaEnabled",
            "IsAlphaSliderVisible",
            "IsAlphaTextInputVisible",
        ];
        let flag = |on: bool| if on { "True" } else { "False" }.to_string();
        let mut subs: Vec<(&str, String)> = NAMES.iter().zip(flags).map(|(n, on)| (*n, flag(on))).collect();
        subs.push(("ColorSpectrumShape", if self.color_ring { "Ring" } else { "Box" }.into()));
        let labels = [
            "IsMoreButtonVisible",
            "IsColorSliderVisible",
            "IsColorChannelTextInputVisible",
            "IsHexInputVisible",
            "Alpha Enabled",
            "IsAlphaSliderVisible",
            "IsAlphaTextInputVisible",
        ];
        let checks = labels.iter().enumerate().map(|(i, label)| {
            let set = this.clone();
            Checkbox::new(SharedString::from(format!("color-flag-{i}")))
                .label(*label)
                .checked(flags[i])
                .disabled(i >= 5 && !flags[4])
                .on_click(move |on: &bool, _, cx| {
                    let on = *on;
                    set.update(cx, |g, cx| {
                        g.color_flags[i] = on;
                        cx.notify();
                    })
                    .ok();
                })
        });
        let shapes = ["Box", "Ring"].iter().enumerate().map(|(i, name)| {
            RadioButton::new(SharedString::from(format!("color-shape-{i}")))
                .label(*name)
                .checked(self.color_ring == (i == 1))
                .on_click(act(&this, move |g| g.color_ring = i == 1))
        });
        let colour = self.color.read(cx).color();
        let options = div()
            .w(px(250.))
            .mt(px(-5.))
            .flex()
            .flex_col()
            .children(checks)
            .child(body("Colorspectrum shape").mt(px(4.)).mb(px(8.)))
            .children(shapes)
            .child(
                div()
                    .mt(px(12.))
                    .child(body("ColorPicker applied on a Rectangle"))
                    .child(
                        div()
                            .mt(px(12.))
                            .h(px(100.))
                            .bg(colour)
                            .border_1()
                            .border_color(cx.winui().color(keys::TEXT_CONTROL_BORDER_BRUSH)),
                    ),
            );
        let picker = self.example(
            "color-picker",
            sample(include_str!("../samples/ColorPickerProperties.txt"), &subs),
            ColorPicker::new("colorPicker", &self.color)
                .more_button(flags[0])
                .color_slider(flags[1])
                .channel_text_input(flags[2])
                .hex_input(flags[3])
                .alpha(flags[4])
                .alpha_slider(flags[5])
                .alpha_text_input(flags[6])
                .spectrum_shape(if self.color_ring { ColorSpectrumShape::Ring } else { ColorSpectrumShape::Box }),
            None,
            Some(options.into_any_element()),
            cx,
        );
        vec![picker]
    }

    fn toggle_button_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let disabled = if self.toggle_disabled { "IsEnabled=\"False\" " } else { "" };
        let simple = self.example(
            "toggle-simple",
            sample(include_str!("../samples/ToggleButtonSimple.txt"), &[("IsEnabled", disabled.into())]),
            ToggleButton::new("Toggle1")
                .label("ToggleButton")
                .checked(self.toggle_on)
                .disabled(self.toggle_disabled)
                .on_click(set_bool(&this, |g, on| g.toggle_on = on)),
            Some(body(if self.toggle_on { "On" } else { "Off" }).into_any_element()),
            Some(
                Checkbox::new("DisableToggle1")
                    .label("Disable ToggleButton")
                    .checked(self.toggle_disabled)
                    .on_click(set_bool(&this, |g, on| g.toggle_disabled = on))
                    .into_any_element(),
            ),
            cx,
        );
        vec![simple]
    }

    fn checkbox_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let two = self.example(
            "check-two",
            sample(include_str!("../samples/CheckBoxTwoState.txt"), &[]),
            Checkbox::new("two-state")
                .label("Two-state CheckBox")
                .checked(self.two_state == Some(true))
                .on_click(set_bool(&this, |g, on| g.two_state = Some(on))),
            Some(
                body(match self.two_state {
                    Some(true) => "You checked the box.",
                    Some(false) => "You unchecked the box.",
                    None => "",
                })
                .into_any_element(),
            ),
            None,
            cx,
        );
        let three_now = self.three_state.unwrap_or(Some(false));
        let three = self.example(
            "check-three",
            sample(include_str!("../samples/CheckBoxThreeState.txt"), &[]),
            Checkbox::new("three-state")
                .label("Three-state CheckBox")
                .checked(three_now == Some(true))
                .indeterminate(three_now.is_none())
                .on_click(set_bool(&this, |g, _| {
                    let next = match g.three_state.unwrap_or(Some(false)) {
                        Some(false) => Some(true),
                        Some(true) => None,
                        None => Some(false),
                    };
                    g.three_state = Some(next);
                })),
            Some(
                body(match self.three_state {
                    Some(Some(true)) => "CheckBox is checked.",
                    Some(Some(false)) => "CheckBox is unchecked.",
                    Some(None) => "CheckBox state is indeterminate.",
                    None => "",
                })
                .into_any_element(),
            ),
            None,
            cx,
        );
        let all = self.options.iter().all(|o| *o);
        let none = self.options.iter().all(|o| !*o);
        let setters: [fn(&mut Gallery, bool); 3] =
            [|g, on| g.options[0] = on, |g, on| g.options[1] = on, |g, on| g.options[2] = on];
        let select_all = self.example(
            "check-all",
            sample(include_str!("../samples/CheckBoxSelectAll.txt"), &[]),
            div()
                .flex()
                .flex_col()
                .child(
                    Checkbox::new("select-all")
                        .label("Select all")
                        .checked(all)
                        .indeterminate(!all && !none)
                        .on_click(set_bool(&this, |g, _| {
                            let all = g.options.iter().all(|o| *o);
                            g.options = [!all; 3];
                        })),
                )
                .children(self.options.iter().enumerate().map(|(i, c)| {
                    div().ml(px(24.)).child(
                        Checkbox::new(SharedString::from(format!("option-{i}")))
                            .label(SharedString::from(format!("Option {}", i + 1)))
                            .checked(*c)
                            .on_click(set_bool(&this, setters[i])),
                    )
                })),
            None,
            None,
            cx,
        );
        vec![two, three, select_all]
    }

    fn radio_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let group = self.example(
            "radio-group",
            sample(include_str!("../samples/RadioButtonGroup.txt"), &[]),
            div().flex().flex_col().child(body("Options:").mb(px(8.))).children((0..3).map(|i| {
                RadioButton::new(SharedString::from(format!("option-radio-{i}")))
                    .label(SharedString::from(format!("Option {}", i + 1)))
                    .checked(self.radio_choice == Some(i))
                    .on_click(act(&this, move |g| g.radio_choice = Some(i)))
            })),
            Some(
                body(match self.radio_choice {
                    Some(i) => format!("You selected Option {}", i + 1),
                    None => "Select an option.".into(),
                })
                .into_any_element(),
            ),
            None,
            cx,
        );
        let fill = |i: usize| -> Hsla {
            match i {
                0 => rgb(0x008000).into(),
                1 => rgb(0xffff00).into(),
                _ => rgb(0xffffff).into(),
            }
        };
        let edge = |i: usize| -> Hsla {
            match i {
                0 => rgb(0x006400).into(),
                1 => rgb(0xffd700).into(),
                _ => rgb(0xffffff).into(),
            }
        };
        let radios = |name: &'static str, selected: usize, set: fn(&mut Gallery, usize)| {
            div().flex().flex_col().child(body(name).mb(px(8.))).child(div().flex().children(
                CHOICES.iter().enumerate().map(|(i, c)| {
                    RadioButton::new(SharedString::from(format!("{name}-{i}")))
                        .label(*c)
                        .checked(selected == i)
                        .on_click(act(&this, move |g| set(g, i)))
                }),
            ))
        };
        let strings = self.example(
            "radio-strings",
            sample(
                include_str!("../samples/RadioButtonStrings.txt"),
                &[
                    ("BackgroundRadioButtonsSubstitution", self.background.to_string()),
                    ("BorderRadioButtonsSubstitution", self.border.to_string()),
                ],
            ),
            div()
                .flex()
                .flex_col()
                .child(radios("Background", self.background, |g, i| g.background = i))
                .child(radios("Border", self.border, |g, i| g.border = i))
                .child(div().h(px(50.)).my(px(10.)).bg(fill(self.background)).border(px(10.)).border_color(edge(self.border))),
            None,
            None,
            cx,
        );
        vec![group, strings]
    }

    fn switch_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let simple = self.example(
            "switch-simple",
            sample(include_str!("../samples/ToggleSwitchSimple.txt"), &[]),
            ToggleSwitch::new("switch-simple")
                .checked(self.switch_simple)
                .on_click(set_bool(&this, |g, on| g.switch_simple = on)),
            None,
            None,
            cx,
        );
        let on = self.switch_work;
        let custom = self.example(
            "switch-custom",
            sample(
                include_str!("../samples/ToggleSwitchCustom.txt"),
                &[
                    ("isOn", if on { "True".into() } else { String::new() }),
                    ("isOff", if on { String::new() } else { "False".into() }),
                ],
            ),
            div()
                .flex()
                .items_center()
                .child(
                    ToggleSwitch::new("ToggleSwitch2")
                        .header("Toggle work")
                        .on_content("Working")
                        .off_content("Do work")
                        .checked(on)
                        .on_click(set_bool(&this, |g, on| g.switch_work = on)),
                )
                .child(self.lifted(on, div().flex_none().size(px(32.)), move || ProgressRing::new().active(on).into_any_element())),
            None,
            None,
            cx,
        );
        vec![simple, custom]
    }

    fn text_box_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let simple = self.example(
            "text-simple",
            sample(include_str!("../samples/SimpleTextbox.txt"), &[]),
            TextBox::new(&self.text_simple),
            None,
            None,
            cx,
        );
        let named = self.example(
            "text-header",
            sample(include_str!("../samples/TextboxHeaderPlaceholderText.txt"), &[]),
            TextBox::new(&self.text_name).header("Enter your name:"),
            None,
            None,
            cx,
        );
        vec![simple, named]
    }

    fn contact_row(first: &str, last: &str, company: &str, cx: &App) -> Div {
        contact_row_in(first, last, company, cx.winui().color(keys::CONTROL_STRONG_FILL_COLOR_DEFAULT))
    }

    fn grid_view_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let t = cx.winui();
        let overlay_bg = t.color(keys::SYSTEM_CONTROL_BACKGROUND_BASE_MEDIUM_BRUSH);
        let overlay_fg = t.color(keys::SYSTEM_CONTROL_FOREGROUND_ALT_HIGH_BRUSH);
        let caption = |text: String| div().text_size(px(12.)).line_height(px(16.)).child(text);
        let title = |i: usize| format!("Item {}", i + 1);
        let image = |i: usize| img(landscape(i + 1)).w(px(190.)).h(px(130.)).object_fit(ObjectFit::Cover);
        let counts = self.data_counts.clone();

        let basic_click = self.grid_basic_click;
        let basic_this = this.clone();
        let basic_sel_this = this.clone();
        let basic = self.example(
            "grid-basic",
            sample(include_str!("../samples/BasicGridviewSimpleDatatemplate.txt"), &[]),
            div()
                .flex()
                .flex_col()
                .child(
                    body("This is a basic GridView that has the full source code below.\nOther samples on this page display only the additional markup needed to customize the specific GridView.")
                        .mb(px(15.)),
                )
                .child(
                    GridView::new("BasicGridView")
                        .items((0..8).map(image))
                        .selected(self.grid_basic_sel.clone())
                        .on_selection_change(move |sel, _, cx| {
                            let sel = sel.to_vec();
                            basic_sel_this
                                .update(cx, |g, cx| {
                                    g.grid_basic_sel = sel;
                                    cx.notify();
                                })
                                .ok();
                        })
                        .on_item_click(move |i, _, cx| {
                            basic_this
                                .update(cx, |g, cx| {
                                    g.grid_basic_click = Some(i);
                                    cx.notify();
                                })
                                .ok();
                        }),
                )
                .child(output(basic_click.map(|i| format!("You clicked {}.", title(i))).unwrap_or_default())),
            None,
            None,
            cx,
        );

        let [col, row, wrap] = [0, 1, 2].map(|i| self.grid_spacing[i].read(cx).value());
        let order = self.grid_items.clone();
        let styled = self.example(
            "grid-layout",
            sample(
                include_str!("../samples/GridviewLayoutCustomization.txt"),
                &[("ColMargin", col.to_string()), ("RowMargin", row.to_string()), ("MaxItems", wrap.to_string())],
            ),
            div()
                .flex()
                .flex_col()
                .child(body("Use the options on the right to control different layout customizations to the GridView below.").mb(px(15.)))
                .child(
                    GridView::new("StyledGrid")
                        .item_margin([col as f32, row as f32, col as f32, row as f32])
                        .max_columns(wrap as usize)
                        .selection_mode(SelectionMode::Single)
                        .items(order.iter().map(|&i| {
                            div()
                                .w(px(100.))
                                .relative()
                                .child(img(landscape(i + 1)).w(px(100.)).h(px(67.)).object_fit(ObjectFit::Cover))
                                .child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .right_0()
                                        .bottom_0()
                                        .h(px(40.))
                                        .px(px(5.))
                                        .py(px(1.))
                                        .bg(overlay_bg)
                                        .opacity(0.75)
                                        .text_color(overlay_fg)
                                        .child(div().text_size(px(14.)).line_height(px(19.)).child(title(i)))
                                        .child(caption(format!("{} Likes", counts[i].1))),
                                )
                        }))
                        .selected(self.grid_styled_sel.clone())
                        .on_selection_change({
                            let this = this.clone();
                            move |sel, _, cx| {
                                let sel = sel.to_vec();
                                this.update(cx, |g, cx| {
                                    g.grid_styled_sel = sel;
                                    cx.notify();
                                })
                                .ok();
                            }
                        }),
                ),
            None,
            Some(
                div()
                    .flex()
                    .flex_col()
                    .children(["Space between columns", "Space between rows", "Maximum number of items before wrapping"].into_iter().enumerate().map(
                        |(i, header)| {
                            NumberBox::new(SharedString::from(format!("grid-space-{i}")), &self.grid_spacing[i])
                                .header(header)
                                .inline_spin_buttons()
                                .w_full()
                                .max_w(px(250.))
                                .mb(px(16.))
                        },
                    ))
                    .into_any_element(),
            ),
            cx,
        );

        const TEMPLATES: [(&str, &str); 4] =
            [("Image", "ImageTemplate"), ("Icon/Text", "IconTextTemplate"), ("Image/Text", "ImageTextTemplate"), ("Text", "TextTemplate")];
        const MODES: [&str; 4] = ["None", "Single", "Multiple", "Extended"];
        let template = self.grid_template;
        let mode = match self.grid_mode {
            0 => SelectionMode::None,
            2 => SelectionMode::Multiple,
            3 => SelectionMode::Extended,
            _ => SelectionMode::Single,
        };
        let [click, drag, reorder, drop] = self.grid_flags;
        let items = order.iter().map(|&i| match template {
            1 => div()
                .w(px(280.))
                .h(px(160.))
                .overflow_hidden()
                .child(
                    div()
                        .flex()
                        .child(img(landscape(i + 1)).w(px(18.)).h(px(12.)).mt(px(4.)).flex_none())
                        .child(div().ml(px(8.)).text_size(px(14.)).line_height(px(19.)).font_weight(FontWeight::SEMIBOLD).child(title(i))),
                )
                .child(caption(DUMMY_TEXTS[i % DUMMY_TEXTS.len()].into()).mt(px(4.)).mr(px(8.)))
                .into_any_element(),
            2 => div()
                .w(px(280.))
                .flex()
                .items_start()
                .child(img(landscape(i + 1)).h(px(100.)).w(px(149.)).flex_none())
                .child(
                    div()
                        .ml(px(8.))
                        .mb(px(8.))
                        .flex()
                        .flex_col()
                        .child(
                            div().mb(px(8.)).text_size(px(20.)).line_height(px(28.)).font_weight(FontWeight::SEMIBOLD).child(title(i)),
                        )
                        .child(caption(format!("{} Views ", counts[i].0)))
                        .child(caption(format!("{} Likes", counts[i].1))),
                )
                .into_any_element(),
            3 => div()
                .w(px(240.))
                .child(div().ml(px(8.)).text_size(px(28.)).line_height(px(36.)).font_weight(FontWeight::SEMIBOLD).child(title(i)))
                .into_any_element(),
            _ => image(i).into_any_element(),
        });
        let preview_template = template;
        let mut content_grid = GridView::new("ContentGridView")
            .selection_mode(mode)
            .right_to_left(self.grid_rtl)
            .items(items)
            .selected(self.grid_content_sel.clone())
            .on_selection_change({
                let this = this.clone();
                move |sel, _, cx| {
                    let sel = sel.to_vec();
                    this.update(cx, |g, cx| {
                        g.grid_content_sel = sel;
                        g.grid_content_touched = true;
                        cx.notify();
                    })
                    .ok();
                }
            });
        if click {
            let this = this.clone();
            content_grid = content_grid.on_item_click(move |i, _, cx| {
                this.update(cx, |g, cx| {
                    g.grid_content_click = Some(g.grid_items[i]);
                    cx.notify();
                })
                .ok();
            });
        }
        // in-list reordering needs all three, as the sample's options text says
        if drag && reorder && drop {
            let order = order.clone();
            let this = this.clone();
            content_grid = content_grid
                .reorder_items(move |slot| match preview_template {
                    0 => img(landscape(order[slot] + 1)).w(px(190.)).h(px(130.)).object_fit(ObjectFit::Cover).into_any_element(),
                    _ => div().p(px(8.)).child(title(order[slot])).into_any_element(),
                })
                .on_reorder(move |from, to, _, cx| {
                    this.update(cx, |g, cx| {
                        let item = g.grid_items.remove(from);
                        g.grid_items.insert(to, item);
                        g.grid_content_sel.clear();
                        cx.notify();
                    })
                    .ok();
                });
        }
        let flag = |i: usize, label: &'static str| {
            let this = this.clone();
            Checkbox::new(SharedString::from(format!("grid-flag-{i}"))).label(label).checked(self.grid_flags[i]).on_click(
                move |on: &bool, _, cx| {
                    let on = *on;
                    this.update(cx, |g, cx| {
                        g.grid_flags[i] = on;
                        if i == 0 {
                            g.grid_content_click = None;
                        }
                        cx.notify();
                    })
                    .ok();
                },
            )
        };
        let note = |text: &'static str| {
            div().w_full().flex().justify_center().mb(px(19.)).child(div().max_w(px(150.)).text_size(px(13.)).line_height(px(17.3)).child(text))
        };
        let display = match template {
            1 => include_str!("../samples/GridViewIconTextTemplate.txt"),
            2 => include_str!("../samples/GridViewImageTextTemplate.txt"),
            3 => include_str!("../samples/GridViewTextTemplate.txt"),
            _ => include_str!("../samples/GridViewImageTemplate.txt"),
        };
        let bool_str = |b: bool| if b { "True" } else { "False" }.to_string();
        let content = self.example(
            "grid-content",
            sample(
                include_str!("../samples/ContentInsideGridview.txt"),
                &[
                    ("ItemTemplate", TEMPLATES[template].1.into()),
                    ("IsItemClickEnabled", bool_str(click)),
                    ("CanDragItems", bool_str(drag)),
                    ("CanDropItems", bool_str(drop)),
                    ("CanReorderItems", bool_str(reorder)),
                    ("SelectionMode", MODES[self.grid_mode].into()),
                    ("FlowDirection", if self.grid_rtl { "RightToLeft" } else { "LeftToRight" }.into()),
                    ("DisplayDT", display.trim_end().into()),
                ],
            ),
            div()
                .flex_1()
                .w_full()
                .flex()
                .flex_col()
                .child(content_grid)
                .child(output(self.grid_content_click.map(|i| format!("You clicked {}.", title(i))).unwrap_or_default()))
                .child(output(match (mode, self.grid_content_touched) {
                    (SelectionMode::None, _) | (_, false) => String::new(),
                    _ => format!("You have selected {} item(s).", self.grid_content_sel.len()),
                })),
            None,
            Some(
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .child(body("ItemTemplate").mb(px(8.)))
                    .child(div().flex().flex_col().gap(px(8.)).children(TEMPLATES.iter().enumerate().map(|(i, (label, _))| {
                        let this = this.clone();
                        RadioButton::new(SharedString::from(format!("grid-template-{i}"))).label(*label).checked(template == i).on_click(
                            move |_, cx| {
                                this.update(cx, |g, cx| {
                                    g.grid_template = i;
                                    cx.notify();
                                })
                                .ok();
                            },
                        )
                    })))
                    .child(ToggleButton::new("grid-rtl").label("Reverse FlowDirection").checked(self.grid_rtl).mt(px(8.)).on_click(
                        set_bool(&this, |g, on| g.grid_rtl = on),
                    ))
                    .child(body("GridView Properties").mt(px(18.)).mb(px(10.)))
                    .child(note("In order to drag, drop, and reorder items within the GridView, make sure the last three boxes are checked below."))
                    .child(note(
                        "Turning on IsItemClickEnabled will allow the user to click on an item (and print output below the GridView), regardless of selection mode.",
                    ))
                    .child(flag(0, "IsItemClickEnabled"))
                    .child(flag(1, "CanDragItems"))
                    .child(flag(2, "CanReorderItems"))
                    .child(flag(3, "AllowDrop"))
                    .child(
                        ComboBox::new("grid-mode")
                            .mt(px(12.))
                            .header("SelectionMode")
                            .items(MODES.map(String::from))
                            .selected_index(Some(self.grid_mode))
                            .on_change({
                                let this = this.clone();
                                move |i: &usize, _, cx| {
                                    let i = *i;
                                    this.update(cx, |g, cx| {
                                        g.grid_mode = i;
                                        if i == 0 {
                                            g.grid_content_touched = false;
                                        }
                                        g.grid_content_sel.clear();
                                        cx.notify();
                                    })
                                    .ok();
                                }
                            }),
                    )
                    .into_any_element(),
            ),
            cx,
        );
        vec![basic, styled, content]
    }

    fn flip_view_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let photos = || scenery().iter().map(|image| img(image.clone()).size_full().object_fit(ObjectFit::Contain));
        let bound = control_infos().iter().map(|(title, icon)| {
            div()
                .size_full()
                .flex()
                .flex_col()
                .child(div().flex_1().flex().items_center().justify_center().child(img(icon.clone()).w(px(36.)).h(px(36.))))
                .child(
                    div()
                        .h(px(60.))
                        .bg(gpui_kit::rgba(0xffffffa5))
                        .flex()
                        .justify_center()
                        .py(px(12.))
                        .text_size(px(28.))
                        .line_height(px(36.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui_kit::black())
                        .child(*title),
                )
        });
        let framed = |flip: FlipView| div().w_full().child(flip.w_full().max_w(px(400.)));
        vec![
            self.example(
                "flip-inline",
                sample(include_str!("../samples/SimpleFlipviewItemsDeclared.txt"), &[]),
                framed(FlipView::new("flip-inline").items(photos()).h(px(270.))),
                None,
                None,
                cx,
            ),
            self.example(
                "flip-bound",
                sample(include_str!("../samples/FlipviewShowingBoundData.txt"), &[]),
                framed(FlipView::new("flip-bound").items(bound).h(px(180.)).border_1().border_color(gpui_kit::black())),
                None,
                None,
                cx,
            ),
            self.example(
                "flip-vertical",
                sample(include_str!("../samples/VerticalFlipview.txt"), &[]),
                framed(FlipView::new("flip-vertical").vertical().items(photos()).h(px(270.))),
                None,
                None,
                cx,
            ),
        ]
    }

    fn tree_view_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let t = cx.winui();
        let border = t.color(keys::TEXT_CONTROL_BORDER_BRUSH);
        let symbols = t.symbol_font();
        fn nodes(list: &[DocNode], templated: bool, symbols: &SharedString) -> Vec<TreeViewNode> {
            list.iter()
                .map(|n| {
                    let content = if templated {
                        let icon = if n.folder {
                            img(folder_image()).w(px(20.)).h(px(20. * 219. / 281.)).into_any_element()
                        } else {
                            div().font_family(symbols.clone()).text_size(px(20.)).child("\u{e8a5}").into_any_element()
                        };
                        div().flex().items_center().child(icon).child(div().w(px(10.))).child(n.name.clone()).into_any_element()
                    } else {
                        div().child(n.name.clone()).into_any_element()
                    };
                    TreeViewNode::new(n.name.clone(), content).expanded(true).children(nodes(&n.children, templated, symbols))
                })
                .collect()
        }
        let tree = |i: usize, mode: SelectionMode, height: f32, g: &Self| {
            let this = this.clone();
            div().h(px(height)).border_1().border_color(border).flex().justify_center().child(
                TreeView::new(SharedString::from(format!("tree-{i}")))
                    .nodes(nodes(&g.trees[i], i == 3, &symbols))
                    .selection_mode(mode)
                    .on_move(move |name, drop, _, cx| {
                        this.update(cx, |g, cx| {
                            move_node(&mut g.trees[i], name, drop);
                            cx.notify();
                        })
                        .ok();
                    })
                    .min_w(px(345.))
                    .max_h(px(400.))
                    .mt(px(12.))
                    .self_start(),
            )
        };
        vec![
            self.example(
                "tree-drag",
                sample(include_str!("../samples/SimpleTreeviewDragDrop.txt"), &[]),
                tree(0, SelectionMode::Single, 280., self),
                None,
                None,
                cx,
            ),
            self.example(
                "tree-multi",
                sample(include_str!("../samples/TreeviewMultiSelectionEnabled.txt"), &[]),
                tree(1, SelectionMode::Multiple, 280., self),
                None,
                None,
                cx,
            ),
            self.example(
                "tree-binding",
                sample(include_str!("../samples/TreeviewDatabindingItemsource.txt"), &[]),
                tree(2, SelectionMode::Single, 200., self),
                None,
                None,
                cx,
            ),
            self.example(
                "tree-selector",
                sample(include_str!("../samples/TreeviewItemtemplateselector.txt"), &[]),
                tree(3, SelectionMode::Single, 200., self),
                None,
                None,
                cx,
            ),
        ]
    }

    fn items_view_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let t = cx.winui();
        let overlay_bg = t.color(keys::SYSTEM_CONTROL_BACKGROUND_BASE_MEDIUM_BRUSH);
        let overlay_fg = t.color(keys::SYSTEM_CONTROL_FOREGROUND_ALT_HIGH_BRUSH);
        let title = |i: usize| format!("Item {}", i + 1);
        let counts = self.data_counts.clone();
        let overlay = move |i: usize| {
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(px(40.))
                .px(px(5.))
                .py(px(1.))
                .bg(overlay_bg)
                .opacity(0.75)
                .text_color(overlay_fg)
                .child(div().text_size(px(14.)).line_height(px(19.)).child(format!("Item {}", i + 1)))
                .child(div().text_size(px(12.)).line_height(px(16.)).child(format!("{} Likes", counts[i].1)))
        };
        let photo = |i: usize| img(landscape(i + 1)).size_full().object_fit(ObjectFit::Cover);
        const COUNT: usize = 13;
        const ASPECTS: [f32; COUNT] =
            [1.4925, 1.4925, 1.4925, 1.4925, 1.4925, 1.4925, 1.4925, 1.4925, 1., 2.56, 0.5, 1., 3.0769];

        let basic = self.example(
            "items-basic",
            sample(include_str!("../samples/BasicItemsview.txt"), &[]),
            div()
                .flex()
                .flex_col()
                .items_start()
                .child(
                    body("This is a basic ItemsView which uses its default StackLayout layout and a simple ItemTemplate.\nHit the Enter key, double-click or double-tap an item to invoke it.")
                        .mb(px(15.)),
                )
                .child(
                    ItemsView::new("BasicItemsView")
                        .w(px(220.))
                        .h(px(400.))
                        .item_size(200., 140.)
                        .items((0..COUNT).map(|i| div().size_full().p(px(4.)).child(photo(i))))
                        .selected(self.items_basic_sel.clone())
                        .on_selection_change({
                            let this = this.clone();
                            move |sel, _, cx| {
                                let sel = sel.to_vec();
                                this.update(cx, |g, cx| {
                                    g.items_basic_sel = sel;
                                    cx.notify();
                                })
                                .ok();
                            }
                        })
                        .on_item_invoked({
                            let this = this.clone();
                            move |i, _, cx| {
                                this.update(cx, |g, cx| {
                                    g.items_basic_invoked = Some(i);
                                    cx.notify();
                                })
                                .ok();
                            }
                        }),
                )
                .child(output(self.items_basic_invoked.map(|i| format!("You invoked {}.", title(i))).unwrap_or_default())),
            None,
            None,
            cx,
        );

        let [line_spacing, item_spacing] = [0, 1].map(|i| self.items_lined[i].read(cx).value() as f32);
        let stack_spacing = self.items_stack_spacing.read(cx).value() as f32;
        let [col_spacing, row_spacing, max_columns] = [0, 1, 2].map(|i| self.items_grid[i].read(cx).value() as f32);
        let layout = match self.items_layout {
            1 => ItemsLayout::UniformGrid {
                min_row_spacing: row_spacing,
                min_column_spacing: col_spacing,
                max_columns: Some(max_columns as usize),
            },
            2 => ItemsLayout::Stack { spacing: stack_spacing },
            _ => ItemsLayout::LinedFlow {
                line_height: if self.items_small_lines { 80. } else { 160. },
                line_spacing,
                min_item_spacing: item_spacing,
                aspect_ratios: ASPECTS.to_vec(),
                min_item_width: 70.,
            },
        };
        let items: Vec<AnyElement> = (0..COUNT)
            .map(|i| match self.items_layout {
                1 => div().relative().w(px(150.)).h(px(150. / ASPECTS[0])).child(photo(i)).child(overlay(i)).into_any_element(),
                2 => div()
                    .w(px(480.))
                    .min_h(px(80.))
                    .max_h(px(100.))
                    .overflow_hidden()
                    .child(
                        div()
                            .flex()
                            .child(img(landscape(i + 1)).w(px(24.)).h(px(16.)).mt(px(4.)).flex_none().object_fit(ObjectFit::Cover))
                            .child(div().ml(px(8.)).text_size(px(14.)).line_height(px(19.)).font_weight(FontWeight::SEMIBOLD).child(title(i))),
                    )
                    .child(
                        div()
                            .mt(px(4.))
                            .mr(px(8.))
                            .mb(px(4.))
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .child(DUMMY_TEXTS[i % DUMMY_TEXTS.len()]),
                    )
                    .into_any_element(),
                _ => div().relative().size_full().min_w(px(70.)).child(photo(i)).child(overlay(i)).into_any_element(),
            })
            .collect();
        let semibold = |text: &'static str| body(text).font_weight(FontWeight::SEMIBOLD);
        let number = |id: &'static str, header: &'static str, state: &Entity<NumberBoxState>| {
            NumberBox::new(id, state).header(header).inline_spin_buttons().w_full().max_w(px(250.)).mb(px(16.))
        };
        let settings = match self.items_layout {
            1 => div()
                .flex()
                .flex_col()
                .child(semibold("UniformGridLayout settings").mt(px(15.)).mb(px(10.)))
                .child(number("items-grid-0", "Minimum space between columns", &self.items_grid[0]))
                .child(number("items-grid-1", "Minimum space between rows", &self.items_grid[1]))
                .child(number("items-grid-2", "Maximum number of items per row before wrapping", &self.items_grid[2])),
            2 => div()
                .flex()
                .flex_col()
                .child(semibold("StackLayout settings").mt(px(15.)).mb(px(10.)))
                .child(number("items-stack", "Space between rows", &self.items_stack_spacing)),
            _ => div()
                .flex()
                .flex_col()
                .child(semibold("LinedFlowLayout settings").mt(px(15.)).mb(px(10.)))
                .child(number("items-lined-0", "Space between lines", &self.items_lined[0]))
                .child(number("items-lined-1", "Minimum space between items on a line", &self.items_lined[1]))
                .child(body("Line height").mb(px(8.)))
                .child(div().flex().flex_col().gap(px(8.)).children(["Small", "Large"].into_iter().enumerate().map(|(i, label)| {
                    let this = this.clone();
                    RadioButton::new(SharedString::from(format!("items-line-{i}"))).label(label).checked(self.items_small_lines == (i == 0)).on_click(
                        move |_, cx| {
                            this.update(cx, |g, cx| {
                                g.items_small_lines = i == 0;
                                cx.notify();
                            })
                            .ok();
                        },
                    )
                }))),
        };
        let swappable = self.example(
            "items-layouts",
            sample(include_str!("../samples/ItemsviewSwappableLayouts.txt"), &[]),
            div()
                .flex()
                .flex_col()
                .items_center()
                .child(body("Use the options on the right to control different layout customizations to the ItemsView below.").mb(px(15.)))
                .child(
                    ItemsView::new("SwappableLayoutsItemsView")
                        .w_full()
                        .max_w(px(500.))
                        .h(px(400.))
                        .layout(layout)
                        .items(items)
                        .selected(self.items_swap_sel.clone())
                        .on_selection_change({
                            let this = this.clone();
                            move |sel, _, cx| {
                                let sel = sel.to_vec();
                                this.update(cx, |g, cx| {
                                    g.items_swap_sel = sel;
                                    cx.notify();
                                })
                                .ok();
                            }
                        }),
                ),
            None,
            Some(
                div()
                    .min_w(px(300.))
                    .flex()
                    .flex_col()
                    .items_start()
                    .child(semibold("Layout").mb(px(8.)))
                    .child(div().flex().flex_col().gap(px(8.)).children(
                        ["LinedFlowLayout", "UniformGridLayout", "StackLayout"].into_iter().enumerate().map(|(i, label)| {
                            let this = this.clone();
                            RadioButton::new(SharedString::from(format!("items-layout-{i}"))).label(label).checked(self.items_layout == i).on_click(
                                move |_, cx| {
                                    this.update(cx, |g, cx| {
                                        g.items_layout = i;
                                        cx.notify();
                                    })
                                    .ok();
                                },
                            )
                        }),
                    ))
                    .child(settings.w_full().min_h(px(300.)))
                    .into_any_element(),
            ),
            cx,
        );

        const MODES: [&str; 4] = ["None", "Single", "Multiple", "Extended"];
        let mode = match self.items_mode {
            0 => SelectionMode::None,
            1 => SelectionMode::Single,
            3 => SelectionMode::Extended,
            _ => SelectionMode::Multiple,
        };
        let mut selection_view = ItemsView::new("SwappableSelectionModesItemsView")
            .w_full()
            .max_w(px(500.))
            .h(px(400.))
            .selection_mode(mode)
            .layout(ItemsLayout::UniformGrid { min_row_spacing: 5., min_column_spacing: 5., max_columns: Some(3) })
            .items((0..COUNT).map(|i| div().relative().w(px(150.)).h(px(150. / ASPECTS[0])).child(photo(i)).child(overlay(i))))
            .selected(self.items_sel.clone())
            .on_selection_change({
                let this = this.clone();
                move |sel, _, cx| {
                    let sel = sel.to_vec();
                    this.update(cx, |g, cx| {
                        g.items_sel = sel;
                        g.items_sel_touched = true;
                        cx.notify();
                    })
                    .ok();
                }
            });
        if self.items_invoke_enabled {
            let this = this.clone();
            selection_view = selection_view.on_item_invoked(move |i, _, cx| {
                this.update(cx, |g, cx| {
                    g.items_invoked = Some(i);
                    cx.notify();
                })
                .ok();
            });
        }
        let bold_line = |bold: &'static str, rest: &'static str| {
            div().child(zoom::text(format!("{bold} {rest}"), [(
                0..bold.len(),
                HighlightStyle { font_weight: Some(FontWeight::BOLD), ..Default::default() },
            )]))
        };
        let row = |label: &'static str| div().h(px(32.)).flex().items_center().mr(px(10.)).child(body(label));
        let selection = self.example(
            "items-selection",
            sample(
                include_str!("../samples/ItemsviewItemInvocationSelection.txt"),
                &[
                    ("SelectionMode", MODES[self.items_mode].into()),
                    ("IsItemInvokedEnabled", if self.items_invoke_enabled { "True" } else { "False" }.into()),
                ],
            ),
            div()
                .flex_1()
                .w_full()
                .flex()
                .flex_col()
                .child(
                    div()
                        .mb(px(15.))
                        .text_size(px(14.))
                        .line_height(px(19.))
                        .child(div().child("You can enable four different selection modes on the right."))
                        .child(bold_line("None", "disables selection all together."))
                        .child(bold_line("Single", "allows for only one item to be selected in the collection."))
                        .child(bold_line(
                            "Multiple",
                            "causes checkboxes to appear within the items, so that multiple items can be chosen from the collection.",
                        ))
                        .child(bold_line(
                            "Extended",
                            "allows the user to select multiple items by using Ctrl+Click to select the individual items they want, or Shift+Click to select a range of contiguous items.",
                        )),
                )
                .child(div().w_full().flex().justify_center().child(selection_view))
                .child(output(self.items_invoked.map(|i| format!("You invoked {}.", title(i))).unwrap_or_default()))
                .child(output(if self.items_sel_touched { format!("You have selected {} item(s).", self.items_sel.len()) } else { String::new() })),
            None,
            Some(
                div()
                    .min_w(px(200.))
                    .flex()
                    .child(div().flex().flex_col().child(row("SelectionMode")).child(row("IsItemInvokedEnabled")))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .child(
                                ComboBox::new("items-mode")
                                    .w_full()
                                    .items(MODES.map(String::from))
                                    .selected_index(Some(self.items_mode))
                                    .on_change({
                                        let this = this.clone();
                                        move |i: &usize, _, cx| {
                                            let i = *i;
                                            this.update(cx, |g, cx| {
                                                g.items_mode = i;
                                                if !g.items_sel.is_empty() {
                                                    g.items_sel.clear();
                                                    g.items_sel_touched = true;
                                                }
                                                cx.notify();
                                            })
                                            .ok();
                                        }
                                    }),
                            )
                            .child(
                                div().h(px(32.)).flex().items_center().child(
                                    Checkbox::new("items-invoke").checked(self.items_invoke_enabled).on_click({
                                        let this = this.clone();
                                        move |on: &bool, _, cx| {
                                            let on = *on;
                                            this.update(cx, |g, cx| {
                                                g.items_invoke_enabled = on;
                                                g.items_invoked = None;
                                                cx.notify();
                                            })
                                            .ok();
                                        }
                                    }),
                                ),
                            ),
                    )
                    .into_any_element(),
            ),
            cx,
        );
        vec![basic, swappable, selection]
    }

    fn list_view_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut samples = self.list_view_core_samples(cx);
        samples.insert(2, self.list_drag_sample(cx));
        samples
    }

    fn list_drag_sample(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let border = cx.winui().color(keys::CONTROL_STRONG_STROKE_COLOR_DEFAULT);
        let fill = cx.winui().color(keys::CONTROL_STRONG_FILL_COLOR_DEFAULT);
        let list = |side: usize, id: &'static str, g: &Gallery, cx: &App| {
            let people = g.list_dd[side].clone();
            let preview_people = people.clone();
            let drop_this = this.clone();
            let sel_this = this.clone();
            ListView::new(id)
                .h(px(400.))
                .min_w(px(350.))
                .border_1()
                .border_color(border)
                .items(people.iter().map(|(first, last, company)| Self::contact_row(first, last, company, cx)))
                .selected(g.list_dd_sel[side].clone())
                .on_selection_change(move |sel, _, cx| {
                    let sel = sel.to_vec();
                    sel_this
                        .update(cx, |g, cx| {
                            g.list_dd_sel[side] = sel;
                            cx.notify();
                        })
                        .ok();
                })
                .drag_items("contacts", move |i| {
                    let (first, last, company) = &preview_people[i];
                    contact_row_in(first, last, company, fill)
                })
                .on_drop(move |drop, _, cx| {
                    let from_side = if drop.source == ElementId::from("DragDropListView") { 0 } else { 1 };
                    let (from, to) = (drop.from, drop.to);
                    drop_this
                        .update(cx, |g, cx| {
                            if from < g.list_dd[from_side].len() {
                                let contact = g.list_dd[from_side].remove(from);
                                let to = to.min(g.list_dd[side].len());
                                g.list_dd[side].insert(to, contact);
                                g.list_dd_sel = [Vec::new(), Vec::new()];
                            }
                            cx.notify();
                        })
                        .ok();
                })
        };
        let left = list(0, "DragDropListView", self, cx);
        let right = list(1, "DragDropListView2", self, cx);
        self.example(
            "list-drag-drop",
            sample(include_str!("../samples/ListviewsDragDropReordering.txt"), &[("SelectionMode", "Single".into())]),
            div()
                .w_full()
                .flex()
                .flex_col()
                .child(div().flex().child(div().flex_1().min_w_0().child(body(
                    "In these ListView controls, you can drag and drop within a list to reorder items, or drag and drop between lists to move items.",
                ))).child(div().flex_1()))
                .child(
                    div()
                        .flex()
                        // Grid cells clip what their MinWidth pushes past them
                        .child(div().flex_1().min_w_0().overflow_hidden().child(left.m(px(12.))))
                        .child(div().flex_1().min_w_0().overflow_hidden().child(right.my(px(12.)))),
                ),
            None,
            None,
            cx,
        )
    }


    fn list_view_core_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let people = contacts();
        let border = cx.winui().color(keys::CONTROL_STRONG_STROKE_COLOR_DEFAULT);
        let select = |f: fn(&mut Gallery, Vec<usize>)| {
            let this = this.clone();
            move |sel: &[usize], _: &mut Window, cx: &mut App| {
                let sel = sel.to_vec();
                this.update(cx, |g, cx| {
                    f(g, sel);
                    cx.notify();
                })
                .ok();
            }
        };
        let basic = self.example(
            "list-basic",
            sample(include_str!("../samples/BasicListviewSimpleDatatemplate.txt"), &[]),
            div()
                .flex()
                .flex_col()
                .child(body(
                    "This is a basic ListView that has the full source code below. Other samples on this page display only the additional markup needed to customize a simple ListView like this one.",
                ).mb(px(16.)))
                .child(
                    ListView::new("BaseExample")
                        .w(px(350.))
                        .h(px(400.))
                        .border_1()
                        .border_color(border)
                        .items(people.iter().map(|(first, last, _)| div().my(px(5.)).child(format!("{first} {last}"))))
                        .selected(self.list_basic.clone())
                        .on_selection_change(select(|g, s| g.list_basic = s)),
                ),
            None,
            None,
            cx,
        );
        const MODES: [&str; 4] = ["None", "Single", "Multiple", "Extended"];
        let mode = match self.list_mode {
            0 => SelectionMode::None,
            2 => SelectionMode::Multiple,
            3 => SelectionMode::Extended,
            _ => SelectionMode::Single,
        };
        let bold = |b: &'static str, rest: &'static str| {
            div().text_size(px(14.)).line_height(px(19.)).child(zoom::text(format!("{b} {rest}"), [(
                0..b.len(),
                HighlightStyle { font_weight: Some(FontWeight::BOLD), ..Default::default() },
            )]))
        };
        let mode_this = this.clone();
        let modes = self.example(
            "list-modes",
            sample(include_str!("../samples/ListviewSelectionSupport.txt"), &[("SelectionMode", MODES[self.list_mode].into())]),
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .mb(px(15.))
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .child(body("You can enable four different selection modes on the right."))
                        .child(bold("None", "disables selection all together."))
                        .child(bold("Single", "allows for only one item to be selected in the list."))
                        .child(bold(
                            "Multiple",
                            "causes checkboxes to appear next to items, so that multiple items can be chosen from the list.",
                        ))
                        .child(bold(
                            "Extended",
                            "allows the user to select multiple items by using Ctrl+Click to select the individual items they want, or Shift+Click to select a range of contiguous items.",
                        )),
                )
                .child(
                    ListView::new("Control2")
                        .w(px(400.))
                        .h(px(400.))
                        .border_1()
                        .border_color(border)
                        .selection_mode(mode)
                        .items(people.iter().map(|(first, last, company)| Self::contact_row(first, last, company, cx)))
                        .selected(self.list_modes.clone())
                        .on_selection_change(select(|g, s| g.list_modes = s)),
                ),
            None,
            Some(
                div()
                    .mt(px(12.))
                    .child(
                        ComboBox::new("list-mode")
                            .header("SelectionMode")
                            .items(MODES.map(String::from))
                            .selected_index(Some(self.list_mode))
                            .on_change(move |i: &usize, _, cx| {
                                let i = *i;
                                mode_this
                                    .update(cx, |g, cx| {
                                        g.list_mode = i;
                                        g.list_modes.clear();
                                        cx.notify();
                                    })
                                    .ok();
                            }),
                    )
                    .into_any_element(),
            ),
            cx,
        );
        let filter_box = |i: usize, header: &'static str| {
            TextBox::new(&self.list_filters[i]).header(header).m(px(8.))
        };
        let filtered = self.example(
            "list-filter",
            sample(include_str!("../samples/ListviewFiltering.txt"), &[]),
            ListView::new("FilteredListView")
                .w(px(400.))
                .h(px(400.))
                .border_1()
                .border_color(border)
                .items(self.list_filtered.iter().map(|&i| {
                    let (first, last, company) = people[i];
                    Self::contact_row(first, last, company, cx)
                }))
                .selected(self.list_filtered_sel.clone())
                .on_selection_change(select(|g, s| g.list_filtered_sel = s)),
            None,
            Some(
                div()
                    .w(px(200.))
                    .flex()
                    .flex_col()
                    .child(body("Filter by...").mx(px(8.)).mt(px(8.)).mb(px(4.)).font_weight(FontWeight::SEMIBOLD))
                    .child(filter_box(0, "First name"))
                    .child(filter_box(1, "Last name"))
                    .child(filter_box(2, "Company"))
                    .into_any_element(),
            ),
            cx,
        );
        let delete_this = this.clone();
        let rows: Vec<usize> = self.list_context.clone();
        let context = self.example(
            "list-context",
            sample(include_str!("../samples/ListviewContextMenus.txt"), &[]),
            div()
                .flex()
                .flex_col()
                .child(body(
                    "This ListView allows users to right click to open a context menu. In this case, the context menu provides the option to delete an entry.",
                ).mb(px(15.)))
                .child(
                    // BorderThickness 1 without a BorderBrush: no border
                    ListView::new("ContextMenuList")
                        .w(px(400.))
                        .h(px(400.))
                        .items(rows.iter().map(|&i| {
                            let (first, last, company) = people[i];
                            Self::contact_row(first, last, company, cx)
                        }))
                        .selected(self.list_context_sel.clone())
                        .on_selection_change(select(|g, s| g.list_context_sel = s))
                        .context_flyout(move |index| {
                            let this = delete_this.clone();
                            MenuFlyout::new().item(MenuFlyoutItem::new("Delete").on_click(move |_, cx| {
                                this.update(cx, |g, cx| {
                                    if index < g.list_context.len() {
                                        g.list_context.remove(index);
                                        g.list_context_sel.clear();
                                    }
                                    cx.notify();
                                })
                                .ok();
                            }))
                        }),
                ),
            None,
            None,
            cx,
        );
        let t = cx.winui();
        let (bubble, bubble_fg) = (t.color(keys::SYSTEM_COLOR_HIGHLIGHT_COLOR_BRUSH), t.color(keys::SYSTEM_COLOR_HIGHLIGHT_TEXT_COLOR_BRUSH));
        let radius = t.radius(keys::CONTROL_CORNER_RADIUS);
        let add = |sent: bool| {
            let this = this.clone();
            move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut App| {
                this.update(cx, |g, cx| {
                    let n = g.list_messages.len() + 1;
                    g.list_messages.push(message(n, sent));
                    cx.notify();
                })
                .ok();
            }
        };
        let messages = self.example(
            "list-messages",
            sample(include_str!("../samples/ListviewMessagingDataLogging.txt"), &[]),
            div()
                .w_full()
                .flex()
                .flex_col()
                .child(body(
                    "This ListView is inverted to grow from the bottom up. It's a good way to display logs or messages, with most recent at the bottom.",
                ).mb(px(15.)))
                .child(
                    ListView::new("InvertedListView")
                        .w_full()
                        .h(px(400.))
                        .border_1()
                        .border_color(border)
                        .selection_mode(SelectionMode::None)
                        .bottom_up()
                        .items(self.list_messages.iter().map(|(text, at, sent)| {
                            div().m(px(4.)).flex().when(*sent, |d| d.justify_end()).child(
                                div()
                                    .w(px(350.))
                                    .min_h(px(75.))
                                    .pl(px(10.))
                                    .pb(px(10.))
                                    .bg(bubble)
                                    .rounded(radius)
                                    .text_color(bubble_fg)
                                    .child(div().pt(px(10.)).text_size(px(20.)).child(text.clone()))
                                    .child(div().pb(px(10.)).text_size(px(15.)).child(at.clone())),
                            )
                        })),
                ),
            None,
            Some(
                div()
                    .flex()
                    .flex_col()
                    .items_end()
                    .child(Button::new("send-message").label("Send Message").mb(px(10.)).on_click(add(true)))
                    .child(Button::new("receive-message").label("Receive Message").on_click(add(false)))
                    .into_any_element(),
            ),
            cx,
        );
        let caption = |text: String| div().text_size(px(12.)).line_height(px(16.)).child(text);
        let images = self.example(
            "list-images",
            sample(include_str!("../samples/ListviewImages.txt"), &[]),
            ListView::new("Control4")
                .w_full()
                .min_w(px(550.))
                .h(px(400.))
                .border_1()
                .border_color(border)
                .items((0..8).map(|i| {
                    let (views, likes) = self.data_counts[i];
                    div()
                        .my(px(12.))
                        .flex()
                        .items_center()
                        .child(img(landscape(i + 1)).w(px(150.)).h(px(100.)).flex_none())
                        .child(
                            div()
                                .ml(px(12.))
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .mb(px(6.))
                                        .text_size(px(14.))
                                        .line_height(px(19.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(format!("Item {}", i + 1)),
                                )
                                .child(
                                    div()
                                        .w(px(350.))
                                        .mb(px(10.))
                                        .font_family(family("Segoe UI"))
                                        .text_size(px(14.))
                                        .line_height(px(19.))
                                        .line_clamp(3)
                                        .text_ellipsis()
                                        .child(DUMMY_TEXTS[i % DUMMY_TEXTS.len()]),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .child(caption(views.to_string()))
                                        .child(caption(" Views ".into()))
                                        .child(caption(" \u{22c5} ".into()))
                                        .child(caption(likes.to_string()).ml(px(5.)))
                                        .child(caption(" Likes".into())),
                                ),
                        )
                }))
                .selected(self.list_images_sel.clone())
                .on_selection_change(select(|g, s| g.list_images_sel = s)),
            None,
            None,
            cx,
        );
        let names: Vec<String> = people.iter().map(|(first, last, _)| format!("{first} {last}")).collect();
        let name_row = |text: String| div().my(px(8.)).child(text);
        let restore_this = this.clone();
        let saved = self.list_saved;
        let restore = self.example(
            "list-restore",
            sample(include_str!("../samples/ListviewRestoreScrollPosition.txt"), &[]),
            ListView::new("RestoreScrollListView")
                .w(px(400.))
                .h(px(220.))
                .border_1()
                .border_color(border)
                .track_scroll(&self.list_restore)
                .items(names.iter().enumerate().map(|(i, name)| name_row(format!("{}. {name}", i + 1))))
                .selected(self.list_restore_sel.clone())
                .on_selection_change(select(|g, s| g.list_restore_sel = s)),
            None,
            Some(
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(8.))
                    .child(Button::new("SavePositionButton").label("Save position").on_click({
                        let this = restore_this.clone();
                        move |_, _, cx| {
                            this.update(cx, |g, cx| {
                                g.list_saved = Some(g.list_restore.logical_scroll_top());
                                cx.notify();
                            })
                            .ok();
                        }
                    }))
                    .child(
                        Button::new("RestorePositionButton").label("Restore position").disabled(saved.is_none()).on_click(
                            move |_, _, cx| {
                                restore_this
                                    .update(cx, |g, cx| {
                                        let handle = &g.list_restore;
                                        if let Some((ix, rel)) = g.list_saved
                                            && let Some(item) = handle.bounds_for_item(ix)
                                        {
                                            let max = handle.max_offset().y;
                                            let y = (handle.bounds().top() + rel - item.top()).clamp(-max, px(0.));
                                            handle.set_offset(point(handle.offset().x, y));
                                        }
                                        cx.notify();
                                    })
                                    .ok();
                            },
                        ),
                    )
                    .into_any_element(),
            ),
            cx,
        );

        let into_this = this.clone();
        let leading = self.list_into_leading;
        let into = self.example(
            "list-into-view",
            sample(include_str!("../samples/ListviewScrollIntoView.txt"), &[]),
            ListView::new("ScrollIntoViewListView")
                .w(px(400.))
                .h(px(220.))
                .border_1()
                .border_color(border)
                .track_scroll(&self.list_into)
                .items((0..10 * names.len()).map(|i| name_row(format!("{}. {}", i + 1, names[i % names.len()]))))
                .selected(self.list_into_sel.clone())
                .on_selection_change(select(|g, s| g.list_into_sel = s)),
            None,
            Some(
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(8.))
                    .child(NumberBox::new("ScrollIndexNumberBox", &self.list_into_index).header("Index").inline_spin_buttons())
                    .child(
                        ComboBox::new("ScrollAlignmentComboBox")
                            .header("Alignment")
                            .items(["Default", "Leading"].map(String::from))
                            .selected_index(Some(leading as usize))
                            .on_change({
                                let this = into_this.clone();
                                move |i: &usize, _, cx| {
                                    let leading = *i == 1;
                                    this.update(cx, |g, cx| {
                                        g.list_into_leading = leading;
                                        cx.notify();
                                    })
                                    .ok();
                                }
                            }),
                    )
                    .child(Button::new("scroll-into-view").label("Scroll into view").on_click(move |_, _, cx| {
                        into_this
                            .update(cx, |g, cx| {
                                let index = g.list_into_index.read(cx).value() as usize;
                                let handle = &g.list_into;
                                if index >= handle.children_count() {
                                    return;
                                }
                                if g.list_into_leading {
                                    if let Some(item) = handle.bounds_for_item(index) {
                                        let max = handle.max_offset().y;
                                        let y = (handle.bounds().top() - item.top()).clamp(-max, px(0.));
                                        handle.set_offset(point(handle.offset().x, y));
                                    }
                                } else {
                                    handle.scroll_to_item(index);
                                }
                                cx.notify();
                            })
                            .ok();
                    }))
                    .into_any_element(),
            ),
            cx,
        );
        let mut keys: Vec<char> = people.iter().filter_map(|(_, last, _)| last.chars().next()).map(|c| c.to_ascii_uppercase()).collect();
        keys.sort_unstable();
        keys.dedup();
        let mut grouped = ListView::new("GroupedListViewCtrl")
            .w(px(400.))
            .h(px(400.))
            .border_1()
            .border_color(border)
            .sticky_headers(self.list_sticky);
        for key in keys {
            grouped = grouped
                .group_header(move || {
                    div().text_size(px(28.)).line_height(px(36.)).font_weight(FontWeight::SEMIBOLD).child(key.to_string())
                })
                .items(people.iter().filter(|(_, last, _)| last.chars().next().map(|c| c.to_ascii_uppercase()) == Some(key)).map(
                    |(first, last, company)| Self::contact_row(first, last, company, cx),
                ));
        }
        let grouped_view = self.example(
            "list-grouped",
            sample(
                include_str!("../samples/ListviewGroupedHeaders.txt"),
                &[("AreStickyGroupHeadersEnabled", if self.list_sticky { "True" } else { "False" }.into())],
            ),
            div()
                .flex()
                .flex_col()
                .child(
                    body("Switch the toggle on the right to enable sticky group headers, which makes the headers stay put at the top of the ListView while scrolling.")
                        .mb(px(15.)),
                )
                .child(
                    grouped
                        .selected(self.list_grouped_sel.clone())
                        .on_selection_change(select(|g, s| g.list_grouped_sel = s)),
                ),
            None,
            Some(
                ToggleSwitch::new("StickySwitch")
                    .header("Sticky Headers")
                    .checked(self.list_sticky)
                    .on_click(set_bool(&this, |g, on| g.list_sticky = on))
                    .into_any_element(),
            ),
            cx,
        );
        vec![basic, modes, grouped_view, filtered, messages, images, context, restore, into]
    }

    fn combo_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let swatch: Option<Hsla> = self.colour.map(|i| match i {
            0 => rgb(0x0000ff).into(),
            1 => rgb(0x008000).into(),
            2 => rgb(0xff0000).into(),
            _ => rgb(0xffff00).into(),
        });
        let pick = |f: fn(&mut Gallery, usize)| {
            let this = this.clone();
            move |i: &usize, _: &mut Window, cx: &mut App| {
                let i = *i;
                this.update(cx, |g, cx| {
                    f(g, i);
                    cx.notify();
                })
                .ok();
            }
        };
        let inline = self.example(
            "combo-inline",
            sample(include_str!("../samples/ComboBoxInline.txt"), &[]),
            div()
                .flex()
                .flex_col()
                .child(
                    ComboBox::new("Combo1")
                        .header("Colors")
                        .placeholder("Pick a color")
                        .items(COLOURS)
                        .selected_index(self.colour)
                        .w(px(200.))
                        .on_change(pick(|g, i| g.colour = Some(i))),
                )
                .child(div().w(px(100.)).h(px(30.)).mt(px(8.)).when_some(swatch, |d, c| d.bg(c))),
            None,
            None,
            cx,
        );
        let font = self.font.unwrap_or(2);
        let source = self.example(
            "combo-source",
            sample(include_str!("../samples/ComboBoxItemsSource.txt"), &[]),
            div()
                .flex()
                .flex_col()
                .child(
                    ComboBox::new("Combo2")
                        .header("Font")
                        .items(FONTS)
                        .selected_index(Some(font))
                        .min_w(px(200.))
                        .on_change(pick(|g, i| g.font = Some(i))),
                )
                .child(body("You can set the font used for this text.").mt(px(8.)).ml(px(8.)).font_family(family(FONTS[font]))),
            None,
            None,
            cx,
        );
        let size = self.font_size;
        let size_index = FONT_SIZES.iter().position(|s| *s == size);
        let submit = this.clone();
        let editable = self.example(
            "combo-editable",
            sample(include_str!("../samples/ComboBoxEditable.txt"), &[]),
            div()
                .flex()
                .flex_col()
                .child(
                    ComboBox::new("Combo3")
                        .header("Font Size")
                        .items(FONT_SIZES.map(|s| s.to_string()))
                        .selected_index(size_index)
                        .editable(&self.font_size_text)
                        .w(px(200.))
                        .on_change(pick(|g, i| g.font_size = FONT_SIZES[i]))
                        .on_text_submitted(move |text, window, cx| {
                            let text = text.clone();
                            submit
                                .update(cx, |g, cx| {
                                    match text.trim().parse::<f32>() {
                                        Ok(v) if FONT_SIZES.contains(&v) || (v > 8. && v < 100.) => g.font_size = v,
                                        _ => {
                                            let old = g.font_size.to_string();
                                            g.font_size_text.update(cx, |s, cx| s.set_value(old, window, cx));
                                        }
                                    }
                                    cx.notify();
                                })
                                .ok();
                        }),
                )
                .child(
                    div()
                        .mt(px(8.))
                        .ml(px(8.))
                        .font_family(family("Segoe UI"))
                        .text_size(px(size))
                        .child("You can set the font size used for this text."),
                ),
            None,
            None,
            cx,
        );
        vec![inline, source, editable]
    }

    /// WinUI Gallery's SettingsPage, in the Community Toolkit's settings cards.
    fn settings(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = cx.winui();
        let secondary = t.color(keys::TEXT_FILL_COLOR_SECONDARY);
        let this = cx.entity().downgrade();
        const THEMES: [&str; 4] = ["Light", "Dark", "High contrast", "Use system setting"];
        let theme_index = if self.theme_system {
            3
        } else {
            match t.variant {
                ThemeVariant::Light => 0,
                ThemeVariant::Dark => 1,
                ThemeVariant::HighContrast => 2,
            }
        };
        let header = |text: &'static str| div().mt(px(30.)).mb(px(6.)).ml(px(1.)).text_size(px(14.)).line_height(px(19.)).font_weight(FontWeight::SEMIBOLD).child(text);
        let theme = SettingsCard::new("set-theme")
            .icon("\u{e790}")
            .header("App theme")
            .description("Select which app theme to display")
            .child(ComboBox::new("set-theme-combo").items(THEMES).selected_index(Some(theme_index)).on_change({
                let this = this.clone();
                move |i: &usize, window, cx| {
                    let i = *i;
                    let variant = match i {
                        0 => ThemeVariant::Light,
                        1 => ThemeVariant::Dark,
                        2 => ThemeVariant::HighContrast,
                        _ => ThemeVariant::from_appearance(window.appearance()),
                    };
                    WinUiTheme::set_variant(variant, cx);
                    this.update(cx, |g, cx| {
                        g.theme_system = i == 3;
                        cx.notify();
                    })
                    .ok();
                }
            }));
        let transition = SettingsCard::new("set-transition")
            .icon("\u{e7c4}")
            .header("Page transition")
            .description("How one page gives way to the next")
            .child(
                ComboBox::new("set-transition-combo")
                    .items(TRANSITIONS.map(|(_, name)| name))
                    .selected_index(TRANSITIONS.iter().position(|(t, _)| *t == self.transition))
                    .on_change({
                        let this = this.clone();
                        move |i: &usize, _, cx| {
                            let i = *i;
                            this.update(cx, |g, cx| {
                                g.transition = TRANSITIONS[i].0;
                                cx.notify();
                            })
                            .ok();
                        }
                    }),
            );
        let samples = SettingsCard::new("set-samples")
            .icon("\u{e8a9}")
            .header("Manage samples")
            .description("Clear your favorite samples")
            .child(Button::new("clear-favourites").label("Remove favorites").min_w(px(120.)).on_click({ let f = act(&this, |g| g.favourites.clear()); move |_, w, cx| f(w, cx) }));
        const CLONE: &str = "git clone https://github.com/EverythingSuckz/gpui-kit-winui";
        let link = |id: &'static str, text: &'static str, url: &'static str| Button::new(id).hyperlink().label(text).navigate_uri(url);
        let about = SettingsExpander::new("set-about")
            .icon_element(img(logo()).size(px(20.)))
            .header("gpui-kit-winui Gallery")
            .description("MIT or Apache-2.0. Samples and assets from WinUI Gallery, \u{a9} Microsoft Corporation (MIT).")
            .child(div().text_color(secondary).child(format!("Version {}", env!("CARGO_PKG_VERSION"))))
            .item(
                SettingsCard::new("set-clone")
                    .header("To clone this repository")
                    .action_icon("\u{e8c8}")
                    .child(div().font_family(family("Cascadia Mono")).text_size(px(14.)).text_color(secondary).child(CLONE))
                    .on_click(|_, _, cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(CLONE.to_string()))),
            )
            .item(
                SettingsCard::new("set-bug")
                    .header("File a bug or request new sample")
                    .action_icon("\u{e8a7}")
                    .on_click(|_, _, cx| cx.open_url(&format!("{}/issues/new", home::REPO))),
            )
            .item(
                SettingsCard::new("set-deps").header("Dependencies & references").content_below(true).child(
                    div()
                        .flex()
                        .flex_col()
                        .items_start()
                        .ml(px(-12.))
                        .child(link("dep-kit", "GPUI Kit", "https://github.com/longbridge/gpui-kit"))
                        .child(link("dep-gpui", "GPUI", "https://www.gpui.rs"))
                        .child(link("dep-gallery", "WinUI Gallery", "https://github.com/microsoft/WinUI-Gallery"))
                        .child(link("dep-xaml", "microsoft-ui-xaml", "https://github.com/microsoft/microsoft-ui-xaml"))
                        .child(link("dep-toolkit", "Windows Community Toolkit", "https://github.com/CommunityToolkit/Windows")),
                ),
            )
            .item(SettingsCard::new("set-disclaimer").header(
                "gpui-kit-winui is an independent port and is not affiliated with or endorsed by Microsoft.",
            ));
        vec![
            div()
                .flex()
                .flex_col()
                .w_full()
                .max_w(px(1064.))
                .mx_auto()
                .gap(px(4.))
                .pb(px(36.))
                .child(header("Appearance & behavior"))
                .child(theme)
                .child(transition)
                .child(samples)
                .child(header("About"))
                .child(about)
                .into_any_element(),
        ]
    }

}

fn roman(mut n: usize) -> String {
    let mut out = String::new();
    for (v, s) in [(100, "C"), (90, "XC"), (50, "L"), (40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")] {
        while n >= v {
            out.push_str(s);
            n -= v;
        }
    }
    out
}

fn gallery(window: &mut Window, cx: &mut App) -> Entity<Gallery> {
    // a frame's callbacks run before it draws, so the second one follows the first drawing
    #[cfg(target_family = "wasm")]
    window.on_next_frame(|window, _| {
        window.on_next_frame(|_, _| {
            if let (Some(page), Ok(event)) = (web_sys::window(), web_sys::Event::new("gallery-drawn")) {
                let _ = page.dispatch_event(&event);
            }
        });
        window.refresh();
    });
    let search = cx.new(|cx| TextBox::state(window, cx).placeholder("Search controls and samples..."));
    let text_simple = cx.new(|cx| TextBox::state(window, cx));
    let text_name = cx.new(|cx| TextBox::state(window, cx).placeholder("Name"));
    let rep_filter = cx.new(|cx| TextBox::state(window, cx));
    let mut slider = |min: f32, max: f32, step: f32, value: f32| {
        cx.new(|_| SliderState::new().min(min).max(max).step(step).default_value(value))
    };
    let sliders = [slider(0., 100., 1., 0.), slider(500., 1000., 10., 800.), slider(0., 100., 1., 0.), slider(-50., 50., 1., 0.)];
    let rep_flow_spacing = [slider(0., 32., 2., 8.), slider(0., 32., 2., 8.)];
    let mut rep_rng = repeater_page::Rng::seeded();
    let rep_recipes = repeater_page::recipes(&mut rep_rng);
    let placeholder = slider(0., 5., 0.5, 0.);
    let color = cx.new(|cx| ColorPickerState::new(window, cx));
    let split_text = cx.new(|cx| {
        let mut s = TextBox::textarea_state(window, cx).placeholder("Type something here").auto_grow(1, 50);
        s.set_value(LOREM, window, cx);
        s
    });
    let list_text = cx.new(|cx| TextBox::textarea_state(window, cx).auto_grow(1, 50));
    let mut number = |value: f64, min: f64, cx: &mut App| {
        cx.new(|cx| NumberBoxState::new(window, cx).range(min, f64::MAX).with_value(value, window, cx))
    };
    let slider_options = [
        number(500., f64::MIN, cx),
        number(1000., f64::MIN, cx),
        number(10., 1., cx),
        number(10., f64::MIN, cx),
    ];
    let list_filters = [(); 3].map(|_| cx.new(|cx| TextBox::state(window, cx)));
    let grid_spacing = [(5., 0., 100.), (5., 0., 100.), (3., 1., 8.)]
        .map(|(value, min, max)| cx.new(|cx| NumberBoxState::new(window, cx).range(min, max).with_value(value, window, cx)));
    let mut spin = |value: f64, min: f64, max: f64, cx: &mut App| {
        cx.new(|cx| NumberBoxState::new(window, cx).range(min, max).with_value(value, window, cx))
    };
    let items_lined = [spin(5., 0., 100., cx), spin(5., 0., 100., cx)];
    let items_stack_spacing = spin(5., 0., 100., cx);
    let items_grid = [spin(5., 0., 100., cx), spin(5., 0., 100., cx), spin(3., 1., 8., cx)];
    let list_into_index = cx.new(|cx| NumberBoxState::new(window, cx).range(0., 999.).large_change(10.).with_value(10., window, cx));
    let font_size_text = cx.new(|cx| {
        let mut s = TextBox::state(window, cx);
        s.set_value("10", window, cx);
        s
    });
    cx.new(|cx| {
        url_page::watch(cx);
        // OnFilterChanged: contacts that match again come back at the end, as in WinUI Gallery
        for filter in &list_filters {
            cx.subscribe_in(filter, window, |g: &mut Gallery, _, e: &InputEvent, _, cx| {
                if !matches!(e, InputEvent::Change) {
                    return;
                }
                let [first, last, company] = [0, 1, 2].map(|i| g.list_filters[i].read(cx).value().to_lowercase());
                let people = contacts();
                let keep = |i: usize| {
                    let (f, l, c) = people[i];
                    f.to_lowercase().contains(&first) && l.to_lowercase().contains(&last) && c.to_lowercase().contains(&company)
                };
                g.list_filtered.retain(|&i| keep(i));
                for i in 0..people.len() {
                    if keep(i) && !g.list_filtered.contains(&i) {
                        g.list_filtered.push(i);
                    }
                }
                g.list_filtered_sel.clear();
                cx.notify();
            })
            .detach();
        }
        for spacing in grid_spacing.iter().chain(&items_lined).chain(&items_grid).chain([&items_stack_spacing]) {
            cx.subscribe(spacing, |_, _, _: &NumberBoxChanged, cx| cx.notify()).detach();
        }
        for (i, option) in slider_options.iter().enumerate() {
            let slider = sliders[1].clone();
            cx.subscribe_in(option, window, move |_, _, e: &NumberBoxChanged, window, cx| {
                let v = e.0 as f32;
                slider.update(cx, |s, cx| match i {
                    0 => s.set_min(v, window, cx),
                    1 => s.set_max(v, window, cx),
                    2 => s.set_step(v, window, cx),
                    _ => {}
                });
                cx.notify();
            })
            .detach();
        }
        let more = more_pages::State::new(window, cx);
        Gallery {
            narrow: false,
            phone: false,
            more,
            info_badge: pages::info_badge::State::new(window, cx),
            info_bar: Default::default(),
            progress_bar: Default::default(),
            person_picture: Default::default(),
            pips_pager: Default::default(),
            breadcrumb_bar: Default::default(),
            selector_bar: Default::default(),
            content_dialog: pages::content_dialog::State::new(window, cx),
            teaching_tip: pages::teaching_tip::State::new(window, cx),
            tab_view: pages::tab_view::State::new(window, cx),
            command_bar: pages::command_bar::State::new(window, cx),
            command_bar_flyout: pages::command_bar_flyout::State::new(window, cx),
            menu_bar: pages::menu_bar::State::new(window, cx),
            menu_flyout: pages::menu_flyout::State::new(window, cx),
            password_box: pages::password_box::State::new(window, cx),
            auto_suggest_box: pages::auto_suggest_box::State::new(window, cx),
            tool_tip: pages::tool_tip::State::new(window, cx),
            calendar_view: pages::calendar_view::State::new(window, cx),
            date_picker: pages::date_picker::State::new(window, cx),
            time_picker: pages::time_picker::State::new(window, cx),
            split_view: pages::split_view::State::new(window, cx),
            pager_control: pages::pager_control::State::new(window, cx),
            swipe_control: pages::swipe_control::State::new(window, cx),
            popup: pages::popup::State::new(window, cx),
            border_page: pages::border::State::new(window, cx),
            canvas: pages::canvas::State::new(window, cx),
            grid: pages::grid::State::new(window, cx),
            stack_panel: pages::stack_panel::State::new(window, cx),
            variable_sized_wrap_grid: pages::variable_sized_wrap_grid::State::new(window, cx),
            wrap_panel: pages::wrap_panel::State::new(window, cx),
            layout_panel: pages::layout_panel::State::new(window, cx),
            viewbox: pages::viewbox::State::new(window, cx),
            text_block: pages::text_block::State::new(window, cx),
            rich_text_block: pages::rich_text_block::State::new(window, cx),
            image: pages::image::State::new(window, cx),
            icon_element: pages::icon_element::State::new(window, cx),
            line: pages::line::State::new(window, cx),
            shape: pages::shape::State::new(window, cx),
            easing_function: pages::easing_function::State::new(window, cx),
        color_page: pages::color::State::new(window, cx),
        design: Default::default(),
        iconography: pages::iconography::State::new(window, cx),
            compact_sizing: pages::compact_sizing::State::new(window, cx),
            table_view: pages::table_view::State::new(window, cx),
            chart: pages::chart::State::new(window, cx),
            scroll_view: pages::scroll_view::State::new(window, cx),
            annotated_scroll_bar: pages::annotated_scroll_bar::State::new(window, cx),
            semantic_zoom: pages::semantic_zoom::State::new(window, cx),
            rich_edit_box: pages::rich_edit_box::State::new(window, cx),
            app_window: pages::app_window::State::new(window, cx),
            app_window_title_bar: pages::app_window_title_bar::State::new(window, cx),
            windowing: pages::windowing::State::new(window, cx),
            app_notification: Default::default(),
            badge_notification: pages::badge_notification::State::new(window, cx),
            jump_list: Default::default(),
            clipboard: pages::clipboard::State::new(window, cx),
            storage_pickers: pages::storage_pickers::State::new(window, cx),
            page_transition: pages::page_transition::State::new(window, cx),
            theme_transition: pages::theme_transition::State::new(),
            implicit_transition: pages::implicit_transition::State::new(window, cx),
            connected_animation: pages::connected_animation::State::new(cx),
            parallax_view: pages::parallax_view::State::new(cx),
            app_bar_button: Default::default(),
        page: url_page::initial().unwrap_or_else(|| "Home".into()).into(),
        frame: cx.new(|_| FrameState::new(url_page::initial().unwrap_or_else(|| "Home".into()).into())),
        pane_open: true,
        favourites: Vec::new(),
        links_scroll: ScrollHandle::new(),
        links_anim: None,
        copied_at: None,
        theme_system: true,
        sample_theme: None,
        entered: web_time::Instant::now(),
        left: (web_time::Instant::now(), None),
        transition: NavigationTransition::Entrance,
        home_favourites: false,
        limits_tab: 0,
        search,
        search_hits: Vec::new(),
        search_filter: None,
        xaml_tab: HashMap::new(),
        code_shown: HashMap::new(),
        places: Default::default(),
        places_page: Default::default(),
        page_origin: Default::default(),
        views: None,
        page_slot: Default::default(),
        lifts: Default::default(),
        navigating: false,
        button_disabled: false,
        button_output: None,
        button2_output: None,
        toggle_on: false,
        toggle_disabled: false,
        two_state: None,
        three_state: None,
        options: [false, true, false],
        radio_choice: None,
        background: 0,
        border: 1,
        switch_simple: false,
        switch_work: true,
        list_basic: Vec::new(),
        list_modes: Vec::new(),
        list_mode: 1,
        data_counts: random_counts(13),
        list_images_sel: Vec::new(),
        list_restore: ScrollHandle::new(),
        list_saved: None,
        list_restore_sel: Vec::new(),
        list_into: ScrollHandle::new(),
        list_into_index,
        list_into_leading: false,
        list_into_sel: Vec::new(),
        list_sticky: false,
        list_grouped_sel: Vec::new(),
        list_dd: [
            contacts().into_iter().map(|(f, l, c)| (f.into(), l.into(), c.into())).collect(),
            [("John", "Doe", "ABC Printers"), ("Jane", "Doe", "XYZ Refrigerators"), ("Santa", "Claus", "North Pole Toy Factory Inc.")]
                .map(|(f, l, c)| (f.into(), l.into(), c.into()))
                .into(),
        ],
        list_dd_sel: [Vec::new(), Vec::new()],
        grid_basic_sel: Vec::new(),
        grid_basic_click: None,
        grid_spacing: grid_spacing.clone(),
        grid_styled_sel: Vec::new(),
        grid_items: (0..8).collect(),
        grid_template: 0,
        grid_rtl: false,
        grid_flags: [false; 4],
        grid_mode: 1,
        grid_content_sel: Vec::new(),
        grid_content_click: None,
        grid_content_touched: false,
        items_basic_sel: Vec::new(),
        items_basic_invoked: None,
        items_layout: 0,
        items_lined: items_lined.clone(),
        items_small_lines: false,
        items_stack_spacing: items_stack_spacing.clone(),
        items_grid: items_grid.clone(),
        items_swap_sel: Vec::new(),
        items_mode: 2,
        items_sel: Vec::new(),
        items_sel_touched: false,
        items_invoke_enabled: false,
        items_invoked: None,
        trees: [documents(), documents(), explorer(), explorer()],
        rep_bars: vec![300., 25., 175.],
        rep_layout: 0,
        rep_rng,
        rep_feed: 1,
        rep_flow_vertical: false,
        rep_flow_align: 0,
        rep_flow_spacing,
        rep_realized: 0,
        rep_anim_scroll: ScrollHandle::new(),
        rep_color: None,
        rep_recipes,
        rep_filter,
        rep_desc: false,
        ptr_items: [pull_to_refresh_page::controls(), pull_to_refresh_page::friends()],
        ptr_added: [0, 0],
        ptr_sel: [Vec::new(), Vec::new()],
        ptr_scroll: [ScrollHandle::new(), ScrollHandle::new()],
        list_filters,
        list_messages: vec![message(1, true)],
        list_filtered: (0..contacts().len()).collect(),
        list_filtered_sel: Vec::new(),
        list_context: (0..contacts().len()).collect(),
        list_context_sel: Vec::new(),
        text_simple,
        text_name,
        colour: None,
        font: None,
        hyperlink_disabled: false,
        repeat_disabled: false,
        repeat_clicks: 0,
        split_colour: 0x008000,
        split_text,
        list_text,
        list_checked: false,
        list_symbol: SYMBOL_LIST,
        sliders,
        slider_options,
        snap_to_ticks: false,
        rating: None,
        rating_caption: "312 ratings",
        rating_clear: false,
        rating_read_only: false,
        placeholder,
        color,
        color_flags: [false, true, true, true, false, true, true],
        color_ring: false,
        font_size: 10.,
        font_size_text,
    }
    })
}

fn main() {
    #[cfg(target_family = "wasm")]
    gpui_kit::platform::web_init();
    #[cfg(not(target_family = "wasm"))]
    let app = gpui_kit::application();
    // the bundled fonts have no CJK: let the browser draw it, as it does emoji
    #[cfg(target_family = "wasm")]
    let app = gpui_kit::Application::with_platform(std::rc::Rc::new(gpui_kit::web::WebPlatform::new_with_backend_and_font_fallback(
        false,
        gpui_kit::web::WebBackendPreference::Auto,
        gpui_kit::web::CanvasFontFallback::EmojiAndCjk,
    )));
    app.run(|cx: &mut App| {
        gpui_kit::init(cx);
        gpui_kit_winui::init(cx);
        gpui_kit_winui::register_app("EverythingSuckz.GpuiKitWinuiGallery", "gpui-kit-winui Gallery", Some(logo()), cx);
        split::watch_states(cx);
        #[cfg(target_family = "wasm")]
        cx.text_system()
            .add_fonts(vec![std::borrow::Cow::Borrowed(include_bytes!("../assets/web/CascadiaMono-Regular.ttf"))])
            .expect("the bundled code font parses");
        // the size WinUI Gallery opens at here, so the two compare 1:1
        let bounds = Bounds::centered(None, size(px(1536.), px(808.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(titlebar_options("gpui-kit-winui Gallery")),
            window_background: gpui_kit_winui::BACKDROP,
            // gpui drops unfocused windows to 30fps; WinUI keeps animating at full rate
            inactive_frame_interval: None,
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, gallery).detach_and_log_err(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        cx.activate(true);
    });
}
