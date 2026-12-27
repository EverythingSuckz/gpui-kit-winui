//! The InfoBar: a banner for a message the user should see, acknowledge or act on.

use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, ElementId, FontWeight, Hsla, IntoElement, ParentElement, Pixels, RenderOnce, SharedString, Styled,
    TextRun, Window, canvas, font, px,
};

use crate::ActiveWinUiTheme as _;
use crate::Button;
use crate::templates::{CONTROL, Override, styles};
use crate::tokens::keys;
use crate::zoom::div;

// InfoBar.xaml: the text blocks' line height at the 14px body size
const LINE_HEIGHT: f32 = 20.;
const TEXT_SIZE: f32 = 14.;
// the message's and action's margins in the horizontal layout (InfoBarPanel)
const MESSAGE_GAP: f32 = 12.;
const ACTION_GAP: f32 = 16.;
// the close button is 38px in a 5px margin
const CLOSE_BUTTON_SIZE: f32 = 38.;
const CLOSE_BUTTON_MARGIN: f32 = 5.;
const CLOSE_GLYPH: &str = "\u{e711}";
// the icon's background circle, under the severity glyph
const ICON_BACKGROUND_GLYPH: &str = "\u{f136}";

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The severity level: the background, the icon and its colours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InfoBarSeverity {
    #[default]
    Informational,
    Success,
    Warning,
    Error,
}

/// Measured sizes from the last frame. The orientation depends on the
/// action's width and on the panel's width, which only layout knows.
#[derive(Default)]
struct Measured {
    panel: f32,
    action: f32,
}

/// A banner with a severity icon, a title and a message, an optional action
/// and a close button. Show and hide it with `open`; `on_close` tells the
/// caller the close button was pressed.
///
/// ```ignore
/// InfoBar::new("saved")
///     .title("Saved")
///     .message("Your changes are saved.")
///     .severity(InfoBarSeverity::Success)
///     .closable(true)
///     .open(self.show_saved)
///     .on_close(move |_, _, cx| { /* set show_saved to false */ })
/// ```
#[derive(IntoElement)]
pub struct InfoBar {
    id: ElementId,
    title: SharedString,
    message: SharedString,
    severity: InfoBarSeverity,
    open: bool,
    icon_visible: bool,
    closable: bool,
    action: Option<AnyElement>,
    on_close: Option<ClickHandler>,
    icon: Option<SharedString>,
    foreground: Option<Hsla>,
    content: Vec<AnyElement>,
}

impl InfoBar {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            title: SharedString::default(),
            message: SharedString::default(),
            severity: InfoBarSeverity::default(),
            open: true,
            icon_visible: true,
            closable: true,
            action: None,
            on_close: None,
            icon: None,
            foreground: None,
            content: Vec::new(),
        }
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = title.into();
        self
    }

    pub fn message(mut self, message: impl Into<SharedString>) -> Self {
        self.message = message.into();
        self
    }

    pub fn severity(mut self, severity: InfoBarSeverity) -> Self {
        self.severity = severity;
        self
    }

    /// `IsOpen`: a closed InfoBar takes no space.
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// `IsIconVisible`: the severity icon on the left.
    pub fn icon_visible(mut self, visible: bool) -> Self {
        self.icon_visible = visible;
        self
    }

    /// `IsClosable`: a close button on the right; on by default, as in WinUI.
    pub fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }

    /// `ActionButton`: a button or hyperlink after the message.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }

    /// `IconSource`: a Segoe Fluent Icons glyph in place of the severity icon.
    pub fn icon(mut self, glyph: impl Into<SharedString>) -> Self {
        self.icon = Some(glyph.into());
        self
    }

    /// `Foreground`: the title's and message's colour.
    pub fn foreground(mut self, color: impl Into<Hsla>) -> Self {
        self.foreground = Some(color.into());
        self
    }

    /// Runs when the close button is pressed. The InfoBar doesn't close
    /// itself: set `open` to false in the handler.
    pub fn on_close(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(handler));
        self
    }
}

/// `Content`: children go below the title and message, after the icon.
impl ParentElement for InfoBar {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.content.extend(elements)
    }
}

/// The close button's template is a button style with AppBarButton colours and no
/// padding (WinUI's InfoBarCloseButtonStyle).
fn close_look(button: Button) -> Button {
    let part = "ContentPresenter";
    let mut button = button
        .override_part(None, part, "BorderThickness", Override::Number(0.))
        .override_part(None, CONTROL, "Padding", Override::Number(0.));
    for (state, bg, border, fg) in [
        (
            None,
            keys::APP_BAR_BUTTON_BACKGROUND,
            keys::APP_BAR_BUTTON_BORDER_BRUSH,
            keys::APP_BAR_BUTTON_FOREGROUND,
        ),
        (
            Some("PointerOver"),
            keys::APP_BAR_BUTTON_BACKGROUND_POINTER_OVER,
            keys::APP_BAR_BUTTON_BORDER_BRUSH,
            keys::APP_BAR_BUTTON_FOREGROUND_POINTER_OVER,
        ),
        (
            Some("Pressed"),
            keys::APP_BAR_BUTTON_BACKGROUND_PRESSED,
            keys::APP_BAR_BUTTON_BORDER_BRUSH,
            keys::APP_BAR_BUTTON_FOREGROUND_PRESSED,
        ),
    ] {
        button = button
            .override_part(state, part, "Background", Override::Resource(bg.into()))
            .override_part(state, part, "BorderBrush", Override::Resource(border.into()))
            .override_part(state, part, "Foreground", Override::Resource(fg.into()));
    }
    button
}

impl RenderOnce for InfoBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if !self.open {
            return div().hidden().into_any_element();
        }
        let measured = window.use_keyed_state(
            ElementId::NamedChild(Arc::new(self.id.clone()), "winui-info-bar".into()),
            cx,
            |_, _| Measured::default(),
        );
        let m = measured.read(cx);
        let (panel_last, action_last) = (m.panel, m.action);
        let t = cx.winui();
        let symbol = t.symbol_font();
        let family = t.font_family.clone();
        let edges = |key: &str| t.edges(key).map(|p| p.as_f32());

        let (bg_key, icon_key, glyph) = match self.severity {
            InfoBarSeverity::Informational => (
                keys::SYSTEM_FILL_COLOR_ATTENTION_BACKGROUND,
                keys::SYSTEM_FILL_COLOR_ATTENTION_BRUSH,
                "\u{f13f}",
            ),
            InfoBarSeverity::Success => (
                keys::SYSTEM_FILL_COLOR_SUCCESS_BACKGROUND,
                keys::SYSTEM_FILL_COLOR_SUCCESS,
                "\u{f13e}",
            ),
            InfoBarSeverity::Warning => (
                keys::SYSTEM_FILL_COLOR_CAUTION_BACKGROUND,
                keys::SYSTEM_FILL_COLOR_CAUTION,
                "\u{f13c}",
            ),
            InfoBarSeverity::Error => (
                keys::SYSTEM_FILL_COLOR_CRITICAL_BACKGROUND,
                keys::SYSTEM_FILL_COLOR_CRITICAL,
                "\u{f13d}",
            ),
        };
        let inverse = t.color(keys::TEXT_FILL_COLOR_INVERSE);
        let primary = t.color(keys::TEXT_FILL_COLOR_PRIMARY);
        let [pad_left, ..] = edges(keys::INFO_BAR_CONTENT_ROOT_PADDING);
        let border_width = t.edges(keys::INFO_BAR_BORDER_THICKNESS)[0];
        let [_, icon_top, icon_right, icon_bottom] = edges(keys::INFO_BAR_ICON_MARGIN);
        let icon_size = t.number(keys::INFO_BAR_ICON_FONT_SIZE);
        let [_, _, panel_right, _] = edges(keys::INFO_BAR_PANEL_MARGIN);
        let [_, vertical_top, _, vertical_bottom] = edges(keys::INFO_BAR_PANEL_VERTICAL_ORIENTATION_PADDING);
        let [_, title_top, _, _] = edges(keys::INFO_BAR_TITLE_HORIZONTAL_ORIENTATION_MARGIN);
        let [_, message_top, _, _] = edges(keys::INFO_BAR_MESSAGE_VERTICAL_ORIENTATION_MARGIN);
        let [_, action_top_h, _, _] = edges(keys::INFO_BAR_ACTION_HORIZONTAL_ORIENTATION_MARGIN);
        let [_, action_top_v, _, _] = edges(keys::INFO_BAR_ACTION_VERTICAL_ORIENTATION_MARGIN);
        let min_height = t.number(keys::INFO_BAR_MIN_HEIGHT);
        let radius = t.radius(keys::CONTROL_CORNER_RADIUS);
        let bg = t.color(bg_key);
        let icon_background = t.color(icon_key);
        let border = t.color(keys::INFO_BAR_BORDER_BRUSH);

        let text_width = |text: &SharedString, weight: FontWeight| {
            if text.is_empty() {
                return 0.;
            }
            let mut f = font(family.clone());
            f.weight = weight;
            let run = TextRun {
                len: text.len(),
                font: f,
                color: Hsla::default(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            window
                .text_system()
                .shape_line(text.clone(), px(TEXT_SIZE), &[run], None)
                .width
                .as_f32()
        };
        let has_title = !self.title.is_empty();
        let has_message = !self.message.is_empty();
        let has_action = self.action.is_some();
        let count = has_title as u8 + has_message as u8 + has_action as u8;
        // InfoBarPanel: side by side when the items fit in the panel, else stacked
        let side_by_side_width = text_width(&self.title, FontWeight::SEMIBOLD)
            + if has_message {
                MESSAGE_GAP + text_width(&self.message, FontWeight::NORMAL)
            } else {
                0.
            }
            + if has_action { ACTION_GAP + action_last } else { 0. };
        let horizontal = count > 1 && panel_last > 0. && side_by_side_width <= panel_last;

        let state = measured.clone();
        let panel_probe = canvas(
            move |bounds: Bounds<Pixels>, window, cx| {
                let now = bounds.size.width.as_f32();
                if state.read(cx).panel != now {
                    state.update(cx, |m, _| m.panel = now);
                    window.request_animation_frame();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();

        let title_fg = self.foreground.unwrap_or(primary);
        let title = has_title.then(|| {
            div()
                .flex_none()
                .text_size(px(TEXT_SIZE))
                .line_height(px(LINE_HEIGHT))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(title_fg)
                .child(self.title.clone())
        });
        let message = has_message.then(|| {
            div()
                .flex_none()
                .text_size(px(TEXT_SIZE))
                .line_height(px(LINE_HEIGHT))
                .text_color(title_fg)
                .child(self.message.clone())
        });
        let action = self.action.map(|action| {
            let state = measured.clone();
            let probe = canvas(
                move |bounds: Bounds<Pixels>, window, cx| {
                    let now = bounds.size.width.as_f32();
                    if state.read(cx).action != now {
                        state.update(cx, |m, _| m.action = now);
                        window.request_animation_frame();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full();
            div().relative().flex().flex_none().child(action).child(probe)
        });

        let body = if horizontal {
            div()
                .flex()
                .flex_row()
                .items_start()
                .children(title.map(|t| t.mt(px(title_top))))
                .children(message.map(|m| m.mt(px(title_top)).ml(px(MESSAGE_GAP))))
                .children(action.map(|a| a.mt(px(action_top_h)).ml(px(ACTION_GAP))))
        } else {
            // stretched, so the title and message wrap to the panel
            div()
                .flex()
                .flex_col()
                .pt(px(vertical_top))
                .pb(px(vertical_bottom))
                .children(title)
                .children(message.map(|m| m.mt(px(message_top))))
                .children(action.map(|a| a.mt(px(action_top_v))))
        };
        let panel = div()
            .relative()
            .flex_1()
            .min_w_0()
            .mr(px(panel_right))
            .child(panel_probe)
            .child(body);

        let icon = self.icon_visible.then(|| {
            let layer = || {
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .font_family(symbol.clone())
                    .text_size(px(icon_size))
                    .line_height(px(icon_size))
            };
            let icon = div().relative().size(px(icon_size));
            // a user icon has no background circle
            let icon = match self.icon.clone() {
                Some(user) => icon.child(layer().text_color(icon_background).child(user)),
                None => icon
                    .child(layer().text_color(icon_background).child(ICON_BACKGROUND_GLYPH))
                    .child(layer().text_color(inverse).child(glyph)),
            };
            div().flex_none().pt(px(icon_top)).pr(px(icon_right)).pb(px(icon_bottom)).child(icon)
        });

        let on_close = self.on_close;
        let close = self.closable.then(|| {
            let button = close_look(
                Button::new(ElementId::NamedChild(Arc::new(self.id.clone()), "winui-info-bar-close".into()))
                    .icon(CLOSE_GLYPH)
                    .template(styles::DEFAULT_BUTTON_STYLE)
                    .accessibility_label("Close")
                    .on_click(move |e, w, cx| {
                        if let Some(handler) = on_close.as_ref() {
                            handler(e, w, cx);
                        }
                    }),
            )
            .w(px(CLOSE_BUTTON_SIZE))
            .h(px(CLOSE_BUTTON_SIZE));
            div().flex_none().p(px(CLOSE_BUTTON_MARGIN)).child(button)
        });

        let content_left = pad_left + if self.icon_visible { icon_size + icon_right } else { 0. };
        // with nothing above it the content takes the panel's place (NoBannerContent)
        let (panel, content) = match self.content {
            content if content.is_empty() => (panel, None),
            content if count == 0 => (div().flex_1().min_w_0().self_center().children(content), None),
            content => (panel, Some(div().pl(px(content_left)).children(content))),
        };
        div()
            .flex()
            .flex_col()
            .relative()
            .w_full()
            .min_h(px(min_height))
            .rounded(radius)
            .bg(bg)
            .border_t(border_width)
            .border_r(border_width)
            .border_b(border_width)
            .border_l(border_width)
            .border_color(border)
            .child(div().flex().flex_row().min_h(px(min_height)).pl(px(pad_left)).children(icon).child(panel).children(close))
            .children(content)

            .into_any_element()
    }
}
