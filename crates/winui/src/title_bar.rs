use std::rc::Rc;
use web_time::Instant;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Bounds, ElementId, InteractiveElement as _, IntoElement, ParentElement, Pixels, RenderOnce,
    SharedString, StatefulInteractiveElement as _, Styled, TitlebarOptions, Window, WindowControlArea, canvas, deferred, hsla,
    px, rgb,
};

use crate::ActiveWinUiTheme as _;
use crate::tokens::keys;
use crate::visual::{CommonState, VisualState, motion_ms, track_pointer};
use crate::zoom::div;

type Handler = Rc<dyn Fn(&mut Window, &mut App)>;

// TitleBar_themeresources.xaml
const EXPANDED_HEIGHT: f32 = 48.;
const COMPACT_HEIGHT: f32 = 32.;
const LEFT_PADDING: f32 = 2.;
const BUTTON_WIDTH: f32 = 40.;
const LEFT_HEADER_PADDING: f32 = 14.;
const MIN_DRAG_WIDTH: f32 = 48.;
const CAPTION_WIDTH: f32 = 46.;
const CLOSE_HOVER: u32 = 0xc42b1c;

/// Window options for a window whose title bar is drawn by [`TitleBar`]. The
/// title still names the window in the taskbar and alt-tab.
pub fn titlebar_options(title: impl Into<SharedString>) -> TitlebarOptions {
    TitlebarOptions { title: Some(title.into()), appears_transparent: true, ..Default::default() }
}

/// WinUI's TitleBar control, with the caption buttons the system would draw.
#[derive(IntoElement)]
pub struct TitleBar {
    title: SharedString,
    subtitle: Option<SharedString>,
    icon: Option<AnyElement>,
    content: Option<AnyElement>,
    on_back: Option<Handler>,
    back_enabled: bool,
    on_pane_toggle: Option<Handler>,
    compact: bool,
    right_header: Option<AnyElement>,
    embedded: bool,
    content_min_width: Option<Pixels>,
}

/// Widths from the last frame, for WinUI's Compact state (title hidden when
/// the content no longer fits).
#[derive(Default)]
struct Squeeze {
    bar: f32,
    slot: f32,
    /// The bar width the content needs beside the title; it comes back there.
    threshold: Option<f32>,
}

impl TitleBar {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            subtitle: None,
            icon: None,
            content: None,
            on_back: None,
            back_enabled: true,
            on_pane_toggle: None,
            compact: false,
            right_header: None,
            embedded: false,
            content_min_width: None,
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<SharedString>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    /// Drawn at up to 16x16.
    pub fn icon(mut self, icon: impl IntoElement) -> Self {
        self.icon = Some(icon.into_any_element());
        self
    }

    /// Centre content, usually a search box. It stretches between the title and
    /// the caption buttons. The bar drags the window everywhere except where
    /// something occludes it, so call `.occlude()` on interactive content (the
    /// buttons here already do).
    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    /// The width the content needs. When the space beside the title gets
    /// narrower, the title and subtitle hide and the content moves left, as
    /// WinUI's TitleBar does once its content no longer fits (WinUI measures
    /// the content; gpui can't, so it is given here).
    pub fn content_min_width(mut self, width: Pixels) -> Self {
        self.content_min_width = Some(width);
        self
    }

    /// Shows the back button.
    pub fn on_back(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_back = Some(Rc::new(handler));
        self
    }

    pub fn back_enabled(mut self, enabled: bool) -> Self {
        self.back_enabled = enabled;
        self
    }

    /// Shows the pane toggle button.
    pub fn on_pane_toggle(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_pane_toggle = Some(Rc::new(handler));
        self
    }

    /// `RightHeader`: beside the caption buttons.
    pub fn right_header(mut self, header: impl IntoElement) -> Self {
        self.right_header = Some(header.into_any_element());
        self
    }

    /// Drawn inside a page rather than as the window's caption: no caption
    /// buttons, and it doesn't drag the window.
    pub fn embedded(mut self, embedded: bool) -> Self {
        self.embedded = embedded;
        self
    }

    /// 32 px tall instead of 48.
    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }
}

impl RenderOnce for TitleBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let embedded = self.embedded;
        if !embedded {
            crate::sync_window_frame(window, cx);
        }
        let active = window.is_window_active();
        let back = self
            .on_back
            .map(|h| bar_button("winui-titlebar-back", "\u{e72b}", "TitleBarBackButton", self.back_enabled, h, window, cx));
        let toggle = self
            .on_pane_toggle
            .map(|h| bar_button("winui-titlebar-pane", "\u{e700}", "TitleBarPaneToggleButton", true, h, window, cx));
        let maximized = window.is_maximized();
        // in a browser the page has no window frame to control
        let captions = (!embedded && !cfg!(target_family = "wasm")).then(|| [
            caption_button("winui-caption-min", "\u{e921}", WindowControlArea::Min, window, cx),
            caption_button(
                "winui-caption-max",
                if maximized { "\u{e923}" } else { "\u{e922}" },
                WindowControlArea::Max,
                window,
                cx,
            ),
            caption_button("winui-caption-close", "\u{e8bb}", WindowControlArea::Close, window, cx),
        ]);

        let squeeze = window.use_keyed_state("winui-titlebar-squeeze", cx, |_, _| Squeeze::default());
        if let Some(min) = self.content_min_width {
            let s = squeeze.read(cx);
            let threshold = match s.threshold {
                // the bar width at which the content would fit beside the title
                None if s.slot > 0. && s.slot < min.as_f32() => Some(s.bar + min.as_f32() - s.slot),
                Some(t) if s.bar >= t => None,
                kept => kept,
            };
            if threshold != s.threshold {
                squeeze.update(cx, |s, _| s.threshold = threshold);
            }
        }
        let squeezed = self.content_min_width.is_some() && squeeze.read(cx).threshold.is_some();
        let probe = |slot: bool| {
            let squeeze = squeeze.clone();
            canvas(
                move |bounds: Bounds<Pixels>, window, cx| {
                    let w = bounds.size.width.as_f32();
                    let s = squeeze.read(cx);
                    if (if slot { s.slot } else { s.bar }) != w {
                        squeeze.update(cx, |s, _| if slot { s.slot = w } else { s.bar = w });
                        window.request_animation_frame();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full()
        };

        let theme = cx.winui();
        let fg = if active {
            theme.color(keys::TEXT_FILL_COLOR_PRIMARY)
        } else {
            theme.color(keys::TEXT_FILL_COLOR_TERTIARY)
        };
        let sub_fg = if active {
            theme.color(keys::TEXT_FILL_COLOR_SECONDARY)
        } else {
            theme.color(keys::TEXT_FILL_COLOR_TERTIARY)
        };

        div()
            .id("winui-titlebar")
            .when(!embedded, |d| d.window_control_area(WindowControlArea::Drag))
            .flex()
            .flex_none()
            .items_center()
            .w_full()
            .relative()
            .h(px(if self.compact { COMPACT_HEIGHT } else { EXPANDED_HEIGHT }))
            .pl(px(LEFT_PADDING))
            .when(self.content_min_width.is_some(), |d| d.child(probe(false)))
            .children(back)
            .children(toggle)
            .child(div().flex_none().w(px(LEFT_HEADER_PADDING)))
            .children(self.icon.map(|icon| {
                div().flex_none().flex().items_center().max_w(px(16.)).max_h(px(16.)).mr(px(16.)).child(icon)
            }))
            .when(!squeezed, |d| {
                d.child(
                    div()
                        .flex_none()
                        .mr(px(8.))
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(fg)
                        .whitespace_nowrap()
                        .child(self.title),
                )
            })
            .children(self.subtitle.filter(|_| !squeezed).map(|s| {
                div()
                    .flex_none()
                    .mr(px(16.))
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(sub_fg)
                    .whitespace_nowrap()
                    .child(s)
            }))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    // TitleBarCompactContentHorizontalAlignment / Margin
                    .map(|d| if squeezed { d.justify_start().pr(px(16.)) } else { d.justify_center() })
                    .when(self.content_min_width.is_some(), |d| d.child(probe(true)))
                    .children(self.content),
            )
            .child(div().flex_none().w(px(MIN_DRAG_WIDTH)).h_full())
            .children(self.right_header.map(|h| div().flex_none().flex().items_center().mr(px(8.)).child(h)))
            // above a ContentDialog's smoke (gpui-base's dialogs start at 10), where WinUI keeps them usable
            .children(captions.map(|c| deferred(div().flex().flex_none().h_full().children(c)).with_priority(100)))
    }
}

fn bar_button(
    id: &'static str,
    glyph: &'static str,
    prefix: &'static str,
    enabled: bool,
    handler: Handler,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let el_id = ElementId::Name(id.into());
    let visual = VisualState::of(&el_id, window, cx);
    let common = visual.read(cx).common(!enabled);
    let theme = cx.winui();
    let suffix = match common {
        CommonState::Normal => "",
        CommonState::PointerOver => "PointerOver",
        CommonState::Pressed => "Pressed",
        CommonState::Disabled => "Disabled",
    };
    let bg_target = theme.color(&format!("{prefix}Background{suffix}"));
    let fg = theme.color(&format!("{prefix}Foreground{suffix}"));
    let symbol = theme.symbol_font();
    let radius = theme.radius(keys::CONTROL_CORNER_RADIUS);
    let ms = motion_ms(83, cx);
    let now = Instant::now();
    let bg = visual.update(cx, |v, _| v.color("bg", bg_target, ms, now));
    if visual.read(cx).animating(now) {
        window.request_animation_frame();
    }
    track_pointer(
        div()
            .id(el_id)
            .occlude()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .w(px(BUTTON_WIDTH))
            .h_full()
            .border(px(2.))
            .border_color(hsla(0., 0., 0., 0.))
            .child(
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(radius)
                    .bg(bg)
                    .font_family(symbol)
                    .text_size(px(16.))
                    .line_height(px(16.))
                    .text_color(fg)
                    .child(glyph),
            )
            .when(enabled, |this| this.on_click(move |_, window, cx| handler(window, cx))),
        &visual,
    )
    .into_any_element()
}

fn caption_button(
    id: &'static str,
    glyph: &'static str,
    area: WindowControlArea,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let el_id = ElementId::Name(id.into());
    let visual = VisualState::of(&el_id, window, cx);
    let common = visual.read(cx).common(false);
    let active = window.is_window_active();
    let theme = cx.winui();
    let close = area == WindowControlArea::Close;
    let (bg, fg) = match (close, common) {
        (true, CommonState::PointerOver) => (rgb(CLOSE_HOVER).into(), rgb(0xffffff).into()),
        (true, CommonState::Pressed) => (hsla(5. / 360., 0.75, 0.43, 0.9), hsla(0., 0., 1., 0.7)),
        (false, CommonState::PointerOver) => {
            (theme.color(keys::SUBTLE_FILL_COLOR_SECONDARY), theme.color(keys::TEXT_FILL_COLOR_PRIMARY))
        }
        (false, CommonState::Pressed) => {
            (theme.color(keys::SUBTLE_FILL_COLOR_TERTIARY), theme.color(keys::TEXT_FILL_COLOR_SECONDARY))
        }
        _ => (
            hsla(0., 0., 0., 0.),
            if active { theme.color(keys::TEXT_FILL_COLOR_PRIMARY) } else { theme.color(keys::TEXT_FILL_COLOR_TERTIARY) },
        ),
    };
    let symbol = theme.symbol_font();
    track_pointer(
        div()
            .id(el_id)
            .occlude()
            .window_control_area(area)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(CAPTION_WIDTH))
            .h_full()
            .bg(bg)
            .font_family(symbol)
            .text_size(px(10.))
            .line_height(px(10.))
            .text_color(fg)
            .child(glyph),
        &visual,
    )
    .into_any_element()
}
