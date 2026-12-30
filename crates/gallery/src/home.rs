//! The Home and All pages, and the page shown for controls not built yet.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use gpui_kit::{
    AnyElement, App, Bounds, Context, Corners, FontWeight, Pixels, RenderImage, Window, canvas, point, Image, ImageFormat, IntoElement, ParentElement, SharedString, Styled, img,
    linear_color_stop, linear_gradient, prelude::*, px,
};
use gpui_kit_winui::templates::{CONTROL, Override};
use gpui_kit_winui::{
    ActiveWinUiTheme as _, Button, ButtonVariants as _, Expander, InfoBar, NavItem, NavigationView, PaneDisplayMode, ProgressRing, ScrollBarVisibility, ScrollViewer, SelectorBar,
    SelectorBarItem, tokens::{ThemeVariant, keys}, tool_tip,
};

use crate::{BUILT, Gallery, body, catalog, control_images::control_image, home_acrylic, logo, more_pages};
use gpui_kit_winui::zoom::{self, div};

pub(crate) const REPO: &str = "https://github.com/EverythingSuckz/gpui-kit-winui";

/// The links along the hero, as WinUI Gallery's header tiles.
const LINKS: [(&str, &str, &str, &str); 6] = [
    ("Getting started", "API docs and a first window with gpui-kit-winui.", "\u{e7be}", "https://docs.rs/gpui-kit-winui"),
    ("Design", "Guidelines and toolkits for building Windows apps.", "\u{e790}", "https://learn.microsoft.com/windows/apps/design/"),
    ("On GitHub", "Source, issues and releases.", "\u{e943}", REPO),
    ("crates.io", "Add gpui-kit-winui to a Cargo project.", "\u{e7b8}", "https://crates.io/crates/gpui-kit-winui"),
    ("GPUI Kit", "The components this kit styles.", "\u{e8f1}", "https://github.com/longbridge/gpui-kit"),
    ("WinUI Gallery", "The app this gallery mirrors, page by page.", "\u{e8a9}", "https://github.com/microsoft/WinUI-Gallery"),
];

/// The home page's Recently added, and whether each is new or updated since the last release.
const NEWS: [(&str, bool); 9] = [
    ("ConnectedAnimation", true),
    ("PageTransition", true),
    ("ParallaxView", true),
    ("AppNotification", true),
    ("BadgeNotificationManager", true),
    ("JumpList", true),
    ("StoragePickers", true),
    ("SystemBackdrops", true),
    ("Chart", false),
];

/// Titles of the pages outside the control catalog (the nav's Fundamentals,
/// Design and Accessibility entries).
pub(crate) const OTHER_PAGES: [(&str, &str); 15] = [
    ("XamlResources", "Resources"),
    ("XamlStyles", "Styles"),
    ("Binding", "Binding"),
    ("Templates", "Templates"),
    ("CustomUserControls", "Custom & User Controls"),
    ("CustomXamlConditionals", "XAML Conditions"),
    ("ScratchPad", "Scratch Pad"),
    ("Color", "Color"),
    ("Geometry", "Geometry"),
    ("Iconography", "Iconography"),
    ("Spacing", "Spacing"),
    ("Typography", "Typography"),
    ("AccessibilityScreenReader", "Screen reader support"),
    ("AccessibilityKeyboard", "Keyboard support"),
    ("AccessibilityColorContrast", "Color contrast"),
];

/// The Design pages, all built.
pub(crate) const DESIGN: [&str; 5] = ["Color", "Geometry", "Iconography", "Spacing", "Typography"];

/// The nav's parents outside the catalog and the pages under each.
const NAV_SECTIONS: [(&str, &str, &str, std::ops::Range<usize>); 3] =
    [("Fundamentals", "Fundamentals", "\u{e8f1}", 0..7), ("Design", "Design", "\u{eb3c}", 7..12), ("Accessibility", "Accessibility", "\u{e776}", 12..15)];

/// A section page's title: a catalog group or one of the nav's other parents.
pub(crate) fn section_title(id: &str) -> Option<&'static str> {
    catalog::GROUPS.iter().find(|g| g.id == id).map(|g| g.title).or_else(|| NAV_SECTIONS.iter().find(|s| s.0 == id).map(|s| s.1))
}

/// Title, description and fallback glyph of any page a card can open.
pub(crate) fn entry(id: &str) -> Option<(&'static str, &'static str, &'static str, &'static str)> {
    if let Some(g) = catalog::GROUPS.iter().find(|g| g.items.iter().any(|i| i.id == id)) {
        let i = g.items.iter().find(|i| i.id == id)?;
        return Some((i.id, i.title, i.description, g.glyph));
    }
    let n = OTHER_PAGES.iter().position(|(p, _)| *p == id)?;
    let glyph = match id {
        "Color" => "\u{e790}",
        "Geometry" => "\u{e743}",
        "Iconography" => "\u{ed58}",
        "Spacing" => "\u{e8b3}",
        "Typography" => "\u{e8d2}",
        _ => NAV_SECTIONS.iter().find(|s| s.3.contains(&n)).map_or("\u{e822}", |s| s.2),
    };
    let description = match id {
        "Color" => "Balanced color design creates clarity and aesthetic harmony.",
        "Geometry" => "Clear geometric design ensures visual coherence and structure.",
        "Iconography" => "Icons are a visual design language that can be used to communicate information quickly and effectively.",
        "Spacing" => "Thoughtful spacing design enhances readability and flow.",
        "Typography" => "Typography design guides attention with intuitive fonts and hierarchy.",
        _ => "",
    };
    Some((OTHER_PAGES[n].0, OTHER_PAGES[n].1, description, glyph))
}

fn items() -> impl Iterator<Item = &'static catalog::Item> {
    catalog::GROUPS.iter().flat_map(|g| g.items.iter())
}

pub(crate) fn item(id: &str) -> Option<&'static catalog::Item> {
    items().find(|i| i.id == id)
}

/// The title of a page the search can find.
pub(crate) fn title(id: &str) -> Option<&'static str> {
    item(id).map(|i| i.title).or_else(|| DESIGN.into_iter().find(|d| *d == id))
}

/// Page id prefix of a search results page (`Search:list`).
pub(crate) const SEARCH_PAGE: &str = "Search:";

/// WinUI Gallery's search (`OnControlsSearchBoxTextChanged`): every
/// space-separated token must be in the title; titles starting with the whole
/// text come first, then by title.
pub(crate) fn search(text: &str) -> Vec<&'static str> {
    let lower = text.to_lowercase();
    let tokens: Vec<&str> = lower.split(' ').collect();
    let mut hits: Vec<(&'static str, String)> = items()
        .map(|i| (i.id, i.title.to_lowercase()))
        .chain(DESIGN.map(|id| (id, id.to_lowercase())))
        .filter(|(_, title)| tokens.iter().all(|t| title.contains(t)))
        .collect();
    hits.sort_by_key(|(_, title)| (!title.starts_with(&lower), title.clone()));
    hits.into_iter().map(|(id, _)| id).collect()
}

pub(crate) fn is_built(id: &str) -> bool {
    BUILT.contains(&id) || DESIGN.contains(&id)
}

/// LIMITATIONS.md's sections, each with its `- **what** why` entries.
fn limitations() -> Vec<(String, Vec<(String, String)>)> {
    let mut sections: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for line in include_str!("../../../LIMITATIONS.md").lines() {
        if let Some(title) = line.strip_prefix("## ") {
            sections.push((title.to_string(), Vec::new()));
        } else if let Some((what, why)) = line.strip_prefix("- **").and_then(|l| l.split_once("**"))
            && let Some((_, rows)) = sections.last_mut()
        {
            rows.push((what.trim_end_matches(['.', ':']).to_string(), without_links(why.trim())));
        }
    }
    sections
}

/// The page a limitation is about, for its picture.
fn limitation_page(what: &str) -> Option<&'static str> {
    let id = match what {
        "Popups stay inside the window" => "Popup",
        "No acrylic" => "Acrylic",
        "Elements can't be scaled" => "TeachingTip",
        "No radial gradients" => "RadialGradientBrush",
        "Fewer languages in the browser" => "CalendarView",
        "One text font in the browser" => "TextBlock",
        "Fewer icons in the browser" | "Iconography" => "IconElement",
        "One window in the browser" => "Windowing",
        "The browser's own file pickers" => "StoragePickers",
        "The browser's own notifications" | "App notifications" => "AppNotification",
        "Badge notifications" => "BadgeNotificationManager",
        "System backdrops" => "SystemBackdrops",
        "No math" => "RichEditBox",
        "Some controls have nothing to run on" => "WebView2",
        "Shapes" => "Shape",
        "Page Transitions" => "PageTransition",
        "Theme Transitions" => "ThemeTransition",
        "Connected Animation" => "ConnectedAnimation",
        // "DatePicker and TimePicker"
        _ => what.split(' ').next()?,
    };
    item(id).map(|i| i.id)
}

/// `[text](url)` as its text.
fn without_links(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, link)) = rest.split_once('[') {
        let Some((label, after)) = link.split_once("](") else {
            break;
        };
        out += before;
        out += label;
        rest = after.split_once(')').map_or("", |(_, after)| after);
    }
    out + rest
}

/// Controls ported so far, and all that can be (the catalog less what gpui can't host).
fn progress() -> (usize, usize) {
    let total = items().filter(|i| more_pages::unsupported(i.id).is_none()).count();
    (BUILT.len(), total)
}

pub(crate) fn cached(key: &'static str, format: ImageFormat, bytes: &'static [u8]) -> Arc<Image> {
    static CACHE: OnceLock<std::sync::Mutex<HashMap<&'static str, Arc<Image>>>> = OnceLock::new();
    let mut cache = CACHE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    cache.entry(key).or_insert_with(|| Arc::new(Image::from_bytes(format, bytes.to_vec()))).clone()
}

/// WinUI Gallery's GalleryHeaderImage (MIT) as WebP: a JPEG loses the transparent corner.
fn header_photo() -> Arc<Image> {
    cached("header", ImageFormat::Webp, include_bytes!("../assets/GalleryHeaderImage.webp"))
}

/// A header tile's picture: WinUI Gallery's where it has one, our own drawings for the rest.
fn tile_image(title: &str) -> Option<Arc<Image>> {
    Some(match title {
        "crates.io" => cached("tile-crates", ImageFormat::Svg, include_bytes!("../assets/HomeHeaderTiles/Crates.svg")),
        "GPUI Kit" => cached("tile-kit", ImageFormat::Svg, include_bytes!("../assets/HomeHeaderTiles/GpuiKit.svg")),
        "Getting started" => logo(),
        "Design" => cached("tile-design", ImageFormat::Png, include_bytes!("../assets/HomeHeaderTiles/Header-WindowsDesign.png")),
        "WinUI Gallery" => cached("tile-winui", ImageFormat::Png, include_bytes!("../assets/HomeHeaderTiles/Header-WinUI.png")),
        _ => return None,
    })
}

/// WinUI Gallery's GitHubIconPath, a PathIcon in TextFillColorPrimary.
fn github_mark(color: gpui_kit::Hsla) -> Arc<Image> {
    static CACHE: OnceLock<std::sync::Mutex<HashMap<u32, Arc<Image>>>> = OnceLock::new();
    let rgba = gpui_kit::Rgba::from(color);
    let hex = (rgba.r * 255.).round() as u32 * 0x10000 + (rgba.g * 255.).round() as u32 * 0x100 + (rgba.b * 255.).round() as u32;
    let mut cache = CACHE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    cache
        .entry(hex)
        .or_insert_with(|| {
            let svg = include_str!("../assets/HomeHeaderTiles/GitHub.svg").replace("currentColor", &format!("#{hex:06x}"));
            Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes()))
        })
        .clone()
}

fn image(id: &str) -> Option<Arc<Image>> {
    static CACHE: OnceLock<std::sync::Mutex<HashMap<String, Arc<Image>>>> = OnceLock::new();
    let bytes = control_image(id)?;
    let mut cache = CACHE.get_or_init(Default::default).lock().ok()?;
    Some(cache.entry(id.to_string()).or_insert_with(|| Arc::new(Image::from_bytes(ImageFormat::Png, bytes.to_vec()))).clone())
}

impl Gallery {
    /// WinUI Gallery's HorizontalScrollContainer: a bar-less horizontal scroller with
    /// FlipView-style arrows that page by the viewport width.
    fn links_scroller(&mut self, content: impl IntoElement, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let handle = self.links_scroll.clone();
        let now = web_time::Instant::now();
        if let Some((from, to, start)) = self.links_anim {
            // ChangeView's animated scroll
            let p = (now - start).as_secs_f32() / 0.25;
            let e = 1. - (1. - p.min(1.)).powi(3);
            handle.set_offset(point(px(-(from + (to - from) * e)), px(0.)));
            if p < 1. {
                window.request_animation_frame();
            } else {
                self.links_anim = None;
            }
        }
        let x = -handle.offset().x.as_f32();
        let max = handle.max_offset().x.as_f32();
        let (back, forward) = (x > 1., x < max - 1.);
        // the extent is only known after layout: draw again once it says otherwise
        let probe = {
            let handle = handle.clone();
            gpui_kit::canvas(
                move |_, window, _| {
                    let x = -handle.offset().x.as_f32();
                    let max = handle.max_offset().x.as_f32();
                    if (x > 1., x < max - 1.) != (back, forward) {
                        // refresh() is ignored mid-draw; this notifies the view next frame
                        window.request_animation_frame();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_0()
        };
        let t = cx.winui();
        let this = cx.entity().downgrade();
        let arrow = |name: &'static str, glyph: &'static str, tip: &'static str, dir: f32| {
            let this = this.clone();
            let handle = handle.clone();
            div()
                .id(name)
                .w(px(16.))
                .h(px(38.))
                .rounded(t.radius(keys::CONTROL_CORNER_RADIUS))
                .bg(t.color(keys::FLIP_VIEW_NEXT_PREVIOUS_BUTTON_BACKGROUND))
                .border_1()
                .border_color(t.color(keys::FLIP_VIEW_NEXT_PREVIOUS_BUTTON_BORDER_BRUSH))
                .text_color(t.color(keys::FLIP_VIEW_NEXT_PREVIOUS_ARROW_FOREGROUND))
                .hover(|d| {
                    d.bg(t.color(keys::FLIP_VIEW_NEXT_PREVIOUS_BUTTON_BACKGROUND_POINTER_OVER))
                        .border_color(t.color(keys::FLIP_VIEW_NEXT_PREVIOUS_BUTTON_BORDER_BRUSH_POINTER_OVER))
                        .text_color(t.color(keys::FLIP_VIEW_NEXT_PREVIOUS_ARROW_FOREGROUND_POINTER_OVER))
                })
                .active(|d| {
                    d.bg(t.color(keys::FLIP_VIEW_NEXT_PREVIOUS_BUTTON_BACKGROUND_PRESSED))
                        .border_color(t.color(keys::FLIP_VIEW_NEXT_PREVIOUS_BUTTON_BORDER_BRUSH_PRESSED))
                        .text_color(t.color(keys::FLIP_VIEW_NEXT_PREVIOUS_ARROW_FOREGROUND_PRESSED))
                })
                .flex()
                .items_center()
                .justify_center()
                .font_family(t.symbol_font())
                .text_size(px(t.number(keys::FLIP_VIEW_BUTTON_FONT_SIZE)))
                .child(glyph)
                .tooltip(tool_tip(tip))
                .on_click(move |_, _, cx| {
                    let width = handle.bounds().size.width.as_f32();
                    let max = handle.max_offset().x.as_f32();
                    let from = -handle.offset().x.as_f32();
                    let to = (from + dir * width).clamp(0., max);
                    this.update(cx, |g, cx| {
                        g.links_anim = Some((from, to, web_time::Instant::now()));
                        cx.notify();
                    })
                    .ok();
                })
        };
        let side = |d: zoom::Div| d.absolute().top_0().bottom_0().flex().items_center().pb(px(16.));
        div()
            .relative()
            .child(ScrollViewer::new("home-links").horizontal(true).vertical(false).horizontal_bar(ScrollBarVisibility::Hidden).track_scroll(&handle).flex().child(content))
            .when(back, |d| d.child(side(div()).left(px(8.)).child(arrow("links-back", "\u{edd9}", "Scroll left", -1.))))
            .when(forward, |d| d.child(side(div()).right(px(8.)).child(arrow("links-forward", "\u{edda}", "Scroll right", 1.))))
            .child(probe)
            .into_any_element()
    }

    pub(crate) fn home(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.winui();
        let dark = t.is_dark();
        // HomePageHeader.xaml: the photo over a backdrop, faded into the page by an opacity mask;
        // gpui has no masks, so the fade runs to the page's own colour (its layer over the base)
        let page_bg = t.color(keys::SOLID_BACKGROUND_FILL_COLOR_BASE).blend(t.color(keys::NAVIGATION_VIEW_CONTENT_BACKGROUND));
        let clear = gpui_kit::Hsla { a: 0., ..page_bg };
        let (backdrop, backdrop_end, photo_opacity) =
            if dark { (gpui_kit::rgb(0x020b20).into(), gpui_kit::rgb(0x020b20).into(), 0.8) } else { (gpui_kit::rgb(0xced8e4).into(), gpui_kit::rgb(0xd5dbe3).into(), 0.9) };
        let backdrop: gpui_kit::Hsla = backdrop;
        let backdrop_end: gpui_kit::Hsla = backdrop_end;
        let text = t.color(keys::TEXT_FILL_COLOR_PRIMARY);
        let secondary = t.color(keys::TEXT_FILL_COLOR_SECONDARY);
        let symbol = t.symbol_font();

        let tile_bg = t.color(keys::ACRYLIC_BACKGROUND_FILL_COLOR_DEFAULT_BRUSH);
        let (stroke, stroke_hover) = (t.color(keys::CONTROL_STROKE_COLOR_DEFAULT), t.color(keys::CONTROL_STROKE_COLOR_SECONDARY));
        let (subtle_hover, subtle_pressed) = (t.color(keys::SUBTLE_FILL_COLOR_SECONDARY), t.color(keys::SUBTLE_FILL_COLOR_TERTIARY));
        let header = move |width: f32| home_acrylic::Header { width, backdrop: (backdrop, backdrop_end), photo_opacity, page: page_bg, dark };
        let under = home_acrylic::Under::default();
        // high contrast has no acrylic
        let photo = (t.variant != ThemeVariant::HighContrast).then(|| header_photo().use_render_image(window, cx)).flatten();
        let made = window.use_keyed_state("home-acrylic", cx, |_, _| None::<(home_acrylic::Header, Arc<RenderImage>)>);
        let make = {
            let under = under.clone();
            canvas(
                move |bounds, window, cx| {
                    let Some(photo) = photo else { return };
                    let header = header(bounds.size.width.as_f32());
                    let last = made.read(cx).clone();
                    let image = match last {
                        Some((of, image)) if of == header => image,
                        last => {
                            let Some(image) = home_acrylic::render(&photo, &header) else { return };
                            made.update(cx, |made, _| *made = Some((header, image.clone())));
                            if let Some((_, old)) = last {
                                cx.drop_image(old, Some(window));
                            }
                            image
                        }
                    };
                    *under.borrow_mut() = Some((bounds, image));
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
        };
        let acrylic = || {
            let (under, laid_out) = (under.clone(), under.clone());
            let paint = move |_: Bounds<Pixels>, at: [Bounds<Pixels>; 2], window: &mut Window, _: &mut App| {
                if let Some((_, image)) = under.borrow().clone() {
                    // fails only if the atlas can't take the image
                    let _ = window.paint_image(at[0], at[1], Corners::all(px(8.)), image, 0, false);
                }
            };
            let place = move |bounds: Bounds<Pixels>, _: &mut Window, _: &mut App| {
                let header = laid_out.borrow().as_ref().map_or(bounds, |(header, _)| *header);
                [bounds, header].map(|b| zoom::place(b).0)
            };
            canvas(place, paint).absolute().inset_0()
        };
        // Tile.xaml: an acrylic card holding a HyperlinkButton, whose hover/pressed fill and border show over it
        let link = |i: usize, (title, description, glyph, url): (&'static str, &'static str, &'static str, &'static str)| {
            div().relative().flex_none().w(px(232.)).h(px(172.)).rounded(px(8.)).bg(tile_bg).child(acrylic()).child(
                div()
                    .id(("home-link", i))
                    .relative()
                    .size_full()
                    .flex()
                    .flex_col()
                    .p(px(23.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(stroke)
                    .hover(|d| d.bg(subtle_hover).border_color(stroke_hover))
                    .active(|d| d.bg(subtle_pressed).border_color(stroke))
                    .cursor_pointer()
                    .child(match tile_image(title).or_else(|| (title == "On GitHub").then(|| github_mark(text))) {
                        Some(im) => div().h(px(36.)).child(img(im).size(px(36.))),
                        None => div().h(px(36.)).pt(px(8.)).font_family(symbol.clone()).text_size(px(24.)).line_height(px(24.)).text_color(text).child(glyph),
                    })
                    .child(div().mt(px(16.)).text_size(px(14.)).line_height(px(19.)).font_weight(FontWeight::SEMIBOLD).child(title))
                    .child(div().mt(px(4.)).text_size(px(12.)).line_height(px(16.)).text_color(secondary).child(description))
                    .child(
                        div()
                            .absolute()
                            .right(px(11.))
                            .bottom(px(11.))
                            .font_family(symbol.clone())
                            .text_size(px(14.))
                            .line_height(px(14.))
                            .text_color(secondary)
                            .child("\u{e8a7}"),
                    )
                    .on_click(move |_, _, cx| cx.open_url(url)),
            )
        };

        let hero = div()
            .relative()
            .flex_none()
            .h(px(home_acrylic::HEIGHT))
            .overflow_hidden()
            .child(make)
            .child(div().absolute().inset_0().bg(linear_gradient(180., linear_color_stop(backdrop, 0.), linear_color_stop(backdrop_end, 1.))))
            .child(img(header_photo()).absolute().top(px(-100.)).left_0().w_full().h(px(500.)).object_fit(gpui_kit::ObjectFit::Cover).opacity(photo_opacity))
            .child(div().absolute().top(px(home_acrylic::FADE.0)).left_0().right_0().h(px(home_acrylic::FADE.1 - home_acrylic::FADE.0)).bg(linear_gradient(180., linear_color_stop(clear, 0.), linear_color_stop(page_bg, 1.))))
            .child(div().absolute().top(px(home_acrylic::FADE.1)).left_0().right_0().bottom_0().bg(page_bg))
            .child(
                div()
                    .absolute()
                    .top(px(44.))
                    .left(self.gutter())
                    .child(body(format!("gpui-kit-winui {}", env!("CARGO_PKG_VERSION"))).text_size(px(18.)).line_height(px(24.)))
                    .child(
                        div()
                            .text_size(px(40.))
                            .line_height(px(52.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(text)
                            .child("gpui-kit-winui Gallery"),
                    ),
            )
            .child(
                div().absolute().left_0().right_0().bottom(px(24.)).child(self.links_scroller(
                    div().flex().gap(px(12.)).px(self.gutter()).children(LINKS.into_iter().enumerate().map(|(i, l)| link(i, l))),
                    window,
                    cx,
                )),
            );

        let this = cx.entity().downgrade();
        let tab = |label: &'static str, glyph: &'static str, favourites: bool| {
            let selected = self.home_favourites == favourites;
            let this = this.clone();
            let t = cx.winui();
            div()
                .id(label)
                .flex()
                .items_center()
                .gap(px(8.))
                .h(px(32.))
                .px(px(16.))
                .rounded_full()
                .border_1()
                .when(selected, |d| {
                    d.bg(t.color(keys::ACCENT_FILL_COLOR_DEFAULT_BRUSH))
                        .border_color(t.color(keys::ACCENT_FILL_COLOR_DEFAULT_BRUSH))
                        .text_color(t.color(keys::TEXT_ON_ACCENT_FILL_COLOR_PRIMARY))
                })
                .when(!selected, |d| {
                    d.bg(t.color(keys::CONTROL_FILL_COLOR_DEFAULT))
                        .border_color(t.color(keys::CONTROL_STROKE_COLOR_DEFAULT))
                        .hover(|d| d.bg(t.color(keys::CONTROL_FILL_COLOR_SECONDARY)))
                })
                .child(div().font_family(t.symbol_font()).text_size(px(14.)).child(glyph))
                .child(div().text_size(px(14.)).line_height(px(19.)).child(label))
                .on_click(move |_, _, cx| {
                    this.update(cx, |g, cx| {
                        g.home_favourites = favourites;
                        cx.notify();
                    })
                    .ok();
                })
        };
        let tabs = div().flex().justify_center().gap(px(8.)).mt(px(28.)).child(tab("Recent", "\u{e823}", false)).child(tab("Favorites", "\u{e734}", true));

        let picked_section = div().flex().flex_col();
        let picked_section = if self.home_favourites {
            let picked: Vec<&'static str> = self.favourites.iter().rev().filter_map(|p| item(p)).map(|i| i.id).collect();
            picked_section.child(section("Favorite samples")).child(if picked.is_empty() {
                body("Pages you mark with the star in their header show up here.").text_color(secondary).into_any_element()
            } else {
                self.cards(picked, false, cx)
            })
        } else {
            picked_section.child(section("Recently added")).child(self.cards(NEWS.iter().map(|(id, _)| *id).collect(), true, cx))
        };

        let built_section = div()
            .flex()
            .flex_col()
            .child(section("Port progress"))
            .child(div().flex().flex_col().gap(px(4.)).child(self.progress_row(cx)).child(self.missing(cx)).child(self.limits(cx)));

        let page = ScrollViewer::new("page-Home")
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(hero)
                    .child(tabs)
                    .child(div().flex().flex_col().px(self.gutter()).pb(self.gutter()).child(picked_section).child(built_section)),
            );
        div().size_full().flex().flex_col().child(page).into_any_element()
    }

    /// WinUI Gallery's SectionPage: a card for each page under a nav parent.
    pub(crate) fn section_page(&mut self, id: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let ids: Vec<&'static str> = match catalog::GROUPS.iter().find(|g| g.id == id) {
            Some(g) => g.items.iter().map(|i| i.id).collect(),
            None => NAV_SECTIONS.iter().find(|s| s.0 == id).map_or(Vec::new(), |s| OTHER_PAGES[s.3.clone()].iter().map(|p| p.0).collect()),
        };
        vec![div().mt(px(24.)).child(self.cards(ids, false, cx)).into_any_element()]
    }

    pub(crate) fn all_controls(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        catalog::GROUPS
            .iter()
            .map(|g| {
                div()
                    .flex()
                    .flex_col()
                    .child(section(g.title))
                    .child(self.cards(g.items.iter().map(|i| i.id).collect(), false, cx))
                    .into_any_element()
            })
            .collect()
    }

    /// WinUI Gallery's control tiles: image, title and a short description.
    /// `news` marks the ones in `NEWS`.
    fn cards(&self, ids: Vec<&'static str>, news: bool, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.winui();
        let card = t.color(keys::CARD_BACKGROUND_FILL_COLOR_DEFAULT);
        let card_hover = t.color(keys::CARD_BACKGROUND_FILL_COLOR_SECONDARY);
        let stroke = t.color(keys::CARD_STROKE_COLOR_DEFAULT);
        let secondary = t.color(keys::TEXT_FILL_COLOR_SECONDARY);
        let accent_text = t.color(keys::ACCENT_TEXT_FILL_COLOR_PRIMARY_BRUSH);
        let symbol = t.symbol_font();
        let this = cx.entity().downgrade();
        let phone = self.phone;
        div()
            .flex()
            .flex_wrap()
            .gap(px(12.))
            .children(ids.into_iter().filter_map(entry).map(|(id, title, description, glyph)| {
                let this = this.clone();
                let built = is_built(id) || more_pages::unsupported(id).is_some();
                let art = match image(id) {
                    Some(im) => img(im).size_full().into_any_element(),
                    None => div()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .font_family(symbol.clone())
                        .text_size(px(32.))
                        .text_color(accent_text)
                        .child(glyph)
                        .into_any_element(),
                };
                div()
                    .id(SharedString::from(format!("card-{id}")))
                    .flex()
                    .items_center()
                    .map(|d| if phone { d.w_full() } else { d.w(px(360.)) })
                    .h(px(90.))
                    .px(px(16.))
                    .gap(px(16.))
                    .rounded(px(8.))
                    .bg(card)
                    .border_1()
                    .border_color(stroke)
                    .hover(|d| d.bg(card_hover))
                    .cursor_pointer()
                    .child(div().flex_none().size(px(48.)).child(art))
                    .child(div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(div().text_size(px(14.)).line_height(px(19.)).font_weight(FontWeight::SEMIBOLD).child(title))
                                    .when(!built, |d| d.child(badge("Not yet", cx)))
                                    .children(NEWS.iter().find(|(n, _)| news && *n == id).map(|(_, new)| if *new { new_badge(cx) } else { badge("Updated", cx) })),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .line_height(px(16.))
                                    .max_h(px(48.))
                                    .overflow_hidden()
                                    .text_color(secondary)
                                    .child(description),
                            ))
                    .on_click(move |_, _, cx| {
                        this.update(cx, |g, cx| g.navigate(id.into(), cx)).ok();
                    })
            }))
            .into_any_element()
    }

    /// One line for how much of the catalog is ported.
    fn progress_row(&self, cx: &Context<Self>) -> AnyElement {
        let t = cx.winui();
        let (ported, total) = progress();
        let pct = ported * 100 / total.max(1);
        div()
            .flex()
            .items_center()
            .gap(px(16.))
            .px(px(16.))
            .py(px(12.))
            .rounded(px(4.))
            .bg(t.color(keys::CARD_BACKGROUND_FILL_COLOR_DEFAULT))
            .border_1()
            .border_color(t.color(keys::CARD_STROKE_COLOR_DEFAULT))
            .child(ProgressRing::new().value(pct as f64).flex_none().size(px(32.)))
            .child(div().flex().flex_col().child(body(format!("{ported} of {total} controls")).font_weight(FontWeight::SEMIBOLD)).child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(t.color(keys::TEXT_FILL_COLOR_SECONDARY))
                        .child(format!("{pct}% ported")),
                ))
            .into_any_element()
    }

    /// The catalog's pages gpui can't host yet, folded; each page says why.
    fn missing(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.winui();
        let secondary = t.color(keys::TEXT_FILL_COLOR_SECONDARY);
        let this = cx.entity().downgrade();
        let count = items().filter(|i| more_pages::unsupported(i.id).is_some()).count();
        let header = div()
            .flex()
            .flex_col()
            .py(px(12.))
            .child(body("Not here yet").font_weight(FontWeight::SEMIBOLD))
            .child(
                div()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(secondary)
                    .child(format!("{count} pages from WinUI Gallery that need something gpui doesn't have, or that gpui does its own way.")),
            );
        let groups = catalog::GROUPS.iter().filter_map(|g| {
            let links: Vec<_> = g
                .items
                .iter()
                .filter(|i| more_pages::unsupported(i.id).is_some())
                .map(|i| {
                    let this = this.clone();
                    Button::new(SharedString::from(format!("missing-{}", i.id))).hyperlink().label(i.title).on_click(move |_, _, cx| {
                        this.update(cx, |g, cx| g.navigate(i.id.into(), cx)).ok();
                    })
                })
                .collect();
            (!links.is_empty()).then(|| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(body(g.title).font_weight(FontWeight::SEMIBOLD))
                    // the links' own padding would set them in from the title
                    .child(div().flex().flex_wrap().ml(px(-11.)).children(links))
            })
        });
        Expander::new("home-missing").header(header).child(div().flex().flex_col().gap(px(16.)).children(groups)).into_any_element()
    }

    /// LIMITATIONS.md, folded.
    fn limits(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.winui();
        let secondary = t.color(keys::TEXT_FILL_COLOR_SECONDARY);
        let header = div()
            .flex()
            .flex_col()
            .py(px(12.))
            .child(body("Known limitations").font_weight(FontWeight::SEMIBOLD))
            .child(div().text_size(px(12.)).line_height(px(16.)).text_color(secondary).child("Where the controls differ from WinUI 3, and why."));
        let sections = limitations();
        let this = cx.entity().downgrade();
        let tab = self.limits_tab.min(sections.len().saturating_sub(1));
        let tabs = SelectorBar::new("limits-tabs")
            .items(sections.iter().map(|(title, _)| SelectorBarItem::new(title.clone())))
            .selected_index(Some(tab))
            .on_change({
                let this = this.clone();
                move |i, _, cx| {
                    let i = *i;
                    this.update(cx, |g, cx| {
                        g.limits_tab = i;
                        cx.notify();
                    })
                    .ok();
                }
            });
        let (fill, fill_hover, stroke) =
            (t.color(keys::CONTROL_FILL_COLOR_DEFAULT), t.color(keys::CONTROL_FILL_COLOR_SECONDARY), t.color(keys::CARD_STROKE_COLOR_DEFAULT));
        let phone = self.phone;
        let tiles = sections.into_iter().nth(tab).map(|(_, rows)| rows).unwrap_or_default().into_iter().enumerate().map(|(i, (what, why))| {
            let page = limitation_page(&what);
            let this = this.clone();
            div()
                .id(("limit", tab * 100 + i))
                .flex()
                .map(|d| if phone { d.w_full() } else { d.w(px(340.)) })
                .gap(px(12.))
                .p(px(12.))
                .rounded(px(4.))
                .bg(fill)
                .border_1()
                .border_color(stroke)
                .children(page.and_then(image).map(|im| div().flex_none().child(img(im).size(px(32.)))))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.))
                        .child(body(what).font_weight(FontWeight::SEMIBOLD))
                        .child(div().text_size(px(12.)).line_height(px(16.)).text_color(secondary).child(why)),
                )
                .when_some(page, |d, page| {
                    d.cursor_pointer().hover(move |d| d.bg(fill_hover)).on_click(move |_, _, cx| {
                        this.update(cx, |g, cx| g.navigate(page.into(), cx)).ok();
                    })
                })
        });
        Expander::new("home-limits")
            .header(header)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(div().mt(px(-8.)).ml(px(-12.)).child(tabs))
                    .child(div().flex().flex_wrap().gap(px(8.)).children(tiles))
                    .child(div().flex().child(Button::new("limits-issues").icon("\u{e8a7}").label("Report a difference").navigate_uri(format!("{REPO}/issues")))),
            )
            .into_any_element()
    }

    /// SearchResultsPage: a top NavigationView filtering the matches by section,
    /// or the no-results panel in the middle of the page.
    pub(crate) fn search_page(&mut self, query: &str, cx: &mut Context<Self>) -> AnyElement {
        let hits = search(query);
        let t = cx.winui();
        let this = cx.entity().downgrade();
        if hits.is_empty() {
            let art = if t.is_dark() {
                cached("no-results-dark", ImageFormat::Webp, include_bytes!("../assets/NoResults.dark.webp"))
            } else {
                cached("no-results-light", ImageFormat::Webp, include_bytes!("../assets/NoResults.light.webp"))
            };
            let accent = t.color(keys::ACCENT_TEXT_FILL_COLOR_PRIMARY_BRUSH);
            let primary = t.color(keys::TEXT_FILL_COLOR_PRIMARY);
            let tips = ["Search by sample name, for example, Button.", "Search by concept, for example, Data binding.", "Search by keyword, for example, Animation."];
            let all = Button::new("search-all")
                .accent()
                .override_part(None, CONTROL, "Padding", Override::Text("15,9,15,10".into()))
                .override_part(None, CONTROL, "CornerRadius", Override::Number(20.))
                .child(div().font_family(t.symbol_font()).text_size(px(14.)).line_height(px(14.)).child("\u{f0e2}"))
                .child("View all samples")
                .on_click(move |_, _, cx| {
                    this.update(cx, |g, cx| g.navigate("All".into(), cx)).ok();
                });
            return ScrollViewer::new("search-no-results")
                .size_full()
                .child(
                    div().min_h_full().flex().flex_col().justify_center().px(px(16.)).child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(12.))
                            .child(img(art).h(px(160.)).w(px(160. * 400. / 401.)))
                            .child(
                                div()
                                    .when(self.phone, |d| d.mt(px(14.)).ml(px(14.)))
                                    .text_size(px(28.))
                                    .line_height(px(36.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_center()
                                    .child(format!("No results found for \"{query}\"")),
                            )
                            .child(body("Try a different search term or browse the samples below.").text_center().max_w(px(500.)))
                            .child(
                                div().w_full().max_w(px(500.)).child(
                                    InfoBar::new("search-tips")
                                        .title("Search tips")
                                        .icon("\u{ea80}")
                                        .foreground(accent)
                                        .closable(false)
                                        // RichTextBlock Margin="0,-16,16,16"
                                        .child(div().mt(px(-16.)).mr(px(16.)).mb(px(16.)).text_color(primary).children(tips.map(|tip| body(format!("\u{2022} {tip}"))))),
                                ),
                            )
                            .child(div().mt(px(12.)).child(all)),
                    ),
                )
                .into_any_element();
        }

        let mut filters: Vec<(SharedString, Vec<&'static str>)> = catalog::GROUPS
            .iter()
            .filter_map(|g| {
                let ids: Vec<&'static str> = g.items.iter().map(|i| i.id).filter(|id| hits.contains(id)).collect();
                (!ids.is_empty()).then(|| (SharedString::from(g.title), ids))
            })
            .collect();
        let all: Vec<&'static str> = filters.iter().flat_map(|(_, ids)| ids.iter().copied()).collect();
        filters.insert(0, ("All".into(), all));
        // a new query starts on All; the same one keeps its filter, as WinUI does
        let selected = match &self.search_filter {
            Some((q, f)) if q.as_ref() == query && filters.iter().any(|(name, _)| name == f) => f.clone(),
            _ => "All".into(),
        };
        let ids = filters.iter().find(|(name, _)| *name == selected).map(|(_, ids)| ids.clone()).unwrap_or_default();
        let query: SharedString = query.to_string().into();
        let gutter = if self.phone { 16. } else { 36. };
        NavigationView::new("search-filters")
            .pane_display_mode(PaneDisplayMode::Top)
            .menu_items(filters.iter().map(|(name, ids)| NavItem::item(name.clone(), format!("{name} ({})", ids.len()))))
            .selected(Some(selected))
            .on_select(move |id, _, cx| {
                let (query, id) = (query.clone(), id.clone());
                this.update(cx, |g, cx| {
                    g.search_filter = Some((query, id));
                    cx.notify();
                })
                .ok();
            })
            .child(
                ScrollViewer::new("search-results")
                    .size_full()
                    .child(div().px(px(gutter)).pt(px(24.)).pb(px(36.)).child(self.cards(ids, false, cx))),
            )
            .into_any_element()
    }

    /// A page for a control that isn't built yet, or that gpui can't host (`note`).
    pub(crate) fn not_built(&mut self, note: Option<&'static str>, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.winui();
        let secondary = t.color(keys::TEXT_FILL_COLOR_SECONDARY);
        let symbol = t.symbol_font();
        let this = cx.entity().downgrade();
        let id = self.page.clone();
        let art = match image(&id) {
            Some(im) => div().size(px(64.)).child(img(im).size_full()),
            None => div().font_family(symbol).text_size(px(56.)).line_height(px(64.)).text_color(secondary).child("\u{e822}"),
        };
        let what = if item(&id).is_some() { "control" } else { "page" };
        let (title, text) = match note {
            Some(note) => (if note.starts_with("Not needed") { "Not needed in gpui" } else { "Not available in gpui" }.to_string(), note.to_string()),
            None => ("Not implemented yet".to_string(), format!("This {what} hasn't been ported to gpui-kit-winui yet.")),
        };
        div()
            .flex()
            .flex_col()
            .items_center()
            .mt(px(48.))
            .mx_auto()
            .max_w(px(520.))
            .p(px(32.))
            .gap(px(12.))
            .rounded(px(8.))
            .bg(t.color(keys::CARD_BACKGROUND_FILL_COLOR_DEFAULT))
            .border_1()
            .border_color(t.color(keys::CARD_STROKE_COLOR_DEFAULT))
            .child(art)
            .child(div().mt(px(4.)).text_size(px(20.)).line_height(px(28.)).font_weight(FontWeight::SEMIBOLD).child(title))
            .child(body(text).text_color(secondary).text_center())
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .mt(px(8.))
                    .child(Button::new("not-built-all").icon("\u{e71d}").label("Browse built controls").accent().on_click(move |_, _, cx| {
                        this.update(cx, |g, cx| g.navigate("All".into(), cx)).ok();
                    }))
                    .child(Button::new("not-built-github").icon("\u{e8a7}").label("Progress on GitHub").navigate_uri(format!("{REPO}#controls"))),
            )
            .into_any_element()
    }
}

/// A caption-size tag. WinUI has no chip or tag control (InfoBadge only holds
/// a dot, number or icon), so it's built from the theme's control colours.
fn badge(text: &'static str, cx: &Context<Gallery>) -> zoom::Div {
    let t = cx.winui();
    div()
        .flex_none()
        .px(px(6.))
        .h(px(18.))
        .flex()
        .items_center()
        .rounded(px(4.))
        .bg(t.color(keys::CONTROL_FILL_COLOR_SECONDARY))
        .border_1()
        .border_color(t.color(keys::CONTROL_STROKE_COLOR_DEFAULT))
        .text_size(px(11.))
        .line_height(px(16.))
        .text_color(t.color(keys::TEXT_FILL_COLOR_SECONDARY))
        .child(text)
}

fn new_badge(cx: &Context<Gallery>) -> zoom::Div {
    let t = cx.winui();
    let accent = t.color(keys::ACCENT_FILL_COLOR_DEFAULT_BRUSH);
    badge("New", cx).bg(accent).border_color(accent).text_color(t.color(keys::TEXT_ON_ACCENT_FILL_COLOR_PRIMARY))
}

fn section(text: impl Into<SharedString>) -> zoom::Div {
    div().mt(px(28.)).mb(px(12.)).text_size(px(20.)).line_height(px(28.)).font_weight(FontWeight::SEMIBOLD).child(text.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_news_are_ported_pages() {
        assert!(NEWS.iter().all(|(id, _)| is_built(id)));
    }

    #[test]
    fn the_limitations_file_reads_as_sections_of_entries() {
        let sections = limitations();
        assert_eq!(sections.len(), 3);
        for (title, rows) in &sections {
            assert!(!rows.is_empty(), "{title} has no entries");
            assert!(rows.iter().all(|(what, why)| !what.is_empty() && !why.is_empty() && !why.contains("](")));
        }
        // each one is shown with its control's picture
        for what in sections.iter().flat_map(|(_, rows)| rows.iter().map(|(what, _)| what)) {
            assert!(limitation_page(what).is_some(), "no page for {what:?}");
        }
        assert_eq!(without_links("in the [README](README.md#controls)."), "in the README.");
    }
}
