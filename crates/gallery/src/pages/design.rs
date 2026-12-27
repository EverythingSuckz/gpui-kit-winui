//! What the Design pages share: copy buttons, info buttons with their tips, and table rows.

use std::collections::HashSet;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{AnyElement, App, ClipboardItem, Context, ElementId, Hsla, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled, Window, px};
use gpui_kit_winui::tokens::keys;
use gpui_kit_winui::{ActiveWinUiTheme as _, Button, ButtonVariants as _, FontIcon, TeachingTip};

use crate::{Gallery, copy_glyphs};
use gpui_kit_winui::zoom::{Div, div};

/// The info buttons whose tips are open.
#[derive(Default)]
pub(crate) struct State {
    tips: HashSet<&'static str>,
}

/// ControlInfoData.json's Docs of each page.
pub(crate) fn docs(page: &str) -> &'static [(&'static str, &'static str)] {
    match page {
        "Color" => &[
            ("Colors in Windows 11", "https://learn.microsoft.com/windows/apps/design/signature-experiences/color"),
            ("Windows UI Kit (Figma)", "https://aka.ms/WinUI/3.0-figma-toolkit"),
            (
                "WinUI Theme Resources (GitHub)",
                "https://github.com/microsoft/microsoft-ui-xaml/blob/main/controls/dev/CommonStyles/Common_themeresources_any.xaml",
            ),
        ],
        "Geometry" => &[
            ("Geometry in Windows 11", "https://learn.microsoft.com/windows/apps/design/signature-experiences/geometry"),
            (
                "WinUI Theme Resources (GitHub)",
                "https://github.com/microsoft/microsoft-ui-xaml/blob/main/controls/dev/CommonStyles/Common_themeresources_any.xaml",
            ),
        ],
        "Iconography" => &[
            ("Iconography in Windows", "https://learn.microsoft.com/windows/apps/design/iconography#system-icons"),
            ("Segoe Fluent Icons font", "https://learn.microsoft.com/windows/apps/design/iconography/segoe-fluent-icons-font"),
            ("Segoe MDL2 Assets font", "https://learn.microsoft.com/windows/apps/design/iconography/segoe-ui-symbol-font"),
        ],
        "Spacing" => &[("Content design basics", "https://learn.microsoft.com/windows/apps/design/basics/content-basics")],
        "Typography" => &[
            ("Typography in Windows Apps", "https://learn.microsoft.com/windows/apps/design/signature-experiences/typography"),
            (
                "XAML theme resources",
                "https://learn.microsoft.com/windows/apps/develop/platform/xaml/xaml-theme-resources#the-xaml-type-ramp",
            ),
        ],
        _ => &[],
    }
}

/// WinUI Gallery's CopyButton: copies `text`, its glyph turning into a check for a moment.
#[derive(IntoElement)]
pub(super) struct CopyButton {
    id: ElementId,
    text: SharedString,
    tooltip: &'static str,
    /// The glyph shown, its size and the padding round it.
    glyph: (SharedString, f32, f32),
    foreground: Option<Hsla>,
}

impl CopyButton {
    pub(super) fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self { id: id.into(), text: text.into(), tooltip: "Copy to clipboard", glyph: ("\u{e8c8}".into(), 16., 7.), foreground: None }
    }

    pub(super) fn glyph(mut self, glyph: impl Into<SharedString>, size: f32, padding: f32) -> Self {
        self.glyph = (glyph.into(), size, padding);
        self
    }

    pub(super) fn tooltip(mut self, tooltip: &'static str) -> Self {
        self.tooltip = tooltip;
        self
    }

    /// Without a fill of its own, in the colour of the tile it is on.
    pub(super) fn on_tile(mut self, foreground: Hsla) -> Self {
        self.foreground = Some(foreground);
        self
    }
}

impl RenderOnce for CopyButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "copied".into());
        let copied = window.use_keyed_state(key, cx, |_, _| None);
        let mut at = *copied.read(cx);
        let (glyph, size, padding) = self.glyph;
        let glyphs = copy_glyphs(glyph, size, &mut at, window, cx);
        let text = self.text;
        Button::new(self.id)
            .p(px(padding))
            .flex_none()
            .when(self.foreground.is_some(), |b| b.subtle())
            .tooltip(self.tooltip)
            .child(div().when_some(self.foreground, |d, color| d.text_color(color)).child(glyphs))
            .on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
                copied.update(cx, |at, cx| {
                    *at = Some(web_time::Instant::now());
                    cx.notify();
                });
            })
    }
}

/// CaptionTextBlockStyle.
pub(super) fn caption(text: impl Into<SharedString>) -> Div {
    div().text_size(px(12.)).line_height(px(16.)).child(text.into())
}

/// A table's column heading.
pub(super) fn heading(text: &'static str, cx: &App) -> Div {
    caption(text).text_color(cx.winui().color(keys::TEXT_FILL_COLOR_SECONDARY))
}

/// DesignRowCardStyle, or DesignRowLightCardStyle when `filled`.
pub(super) fn row(filled: bool, cx: &App) -> Div {
    let t = cx.winui();
    div()
        .flex()
        .items_center()
        .min_h(px(68.))
        .rounded(t.radius(keys::CONTROL_CORNER_RADIUS))
        .when(filled, |d| d.bg(t.color(keys::CARD_BACKGROUND_FILL_COLOR_DEFAULT)))
}

/// The accent-coloured block a row shows its value with.
pub(super) fn swatch(width: f32, cx: &App) -> Div {
    div().flex_none().w(px(width)).h(px(20.)).bg(cx.winui().color(keys::ACCENT_FILL_COLOR_DEFAULT_BRUSH))
}

impl Gallery {
    /// An info button at `(x, y)` on a picture, opening a TeachingTip.
    pub(super) fn info_button(&self, id: &'static str, (x, y): (f32, f32), title: &'static str, subtitle: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let set = move |open: bool, cx: &mut App| {
            this.update(cx, |g, cx| {
                match open {
                    true => g.design.tips.insert(id),
                    false => g.design.tips.remove(id),
                };
                cx.notify();
            })
            .ok();
        };
        let show = set.clone();
        let tip = TeachingTip::new(SharedString::from(format!("{id}-tip")))
            .title(title)
            .open(self.design.tips.contains(id))
            .on_closed(move |_, _, cx| set(false, cx))
            .target(Button::new(id).p(px(4.)).tooltip(title).child(FontIcon::new("\u{e946}").font_size(px(16.))).on_click(move |_, _, cx| show(true, cx)));
        div().absolute().left(px(x)).top(px(y)).child(if subtitle.is_empty() { tip } else { tip.subtitle(subtitle) }).into_any_element()
    }
}
