use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::base;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Bounds, BoxShadow, ElementId, Font, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    RenderOnce, SharedString, Styled as _, TextRun, Window, canvas, div, font, px,
};

use crate::ActiveWinUiTheme as _;
use crate::tokens::keys;
use crate::visual::{CommonState, VisualState, track_pointer};
use crate::{MenuFlyout, MenuFlyoutItem};

type ClickHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;

// BreadcrumbBar_themeresources.xaml and BreadcrumbBar.xaml
const CHEVRON: &str = "\u{e974}";
const ELLIPSIS: &str = "\u{e712}";
// Button Padding="1,3"; the ellipsis TextBlock adds Padding="3"; ContentPresenter LineHeight="20"
const ITEM_PADDING_X: f32 = 1.;
const ITEM_PADDING_Y: f32 = 3.;
const ELLIPSIS_PADDING: f32 = 3.;
const LINE_HEIGHT: f32 = 20.;
const ITEM_HEIGHT: f32 = LINE_HEIGHT + 2. * ITEM_PADDING_Y;

/// WinUI's BreadcrumbBar: a trail of text items separated by chevrons, the
/// last one being the current item (not clickable). When the trail is too
/// wide, the leading items collapse into an ellipsis that opens a
/// [`MenuFlyout`] listing them, nearest first.
#[derive(IntoElement)]
pub struct BreadcrumbBar {
    id: ElementId,
    items: Vec<SharedString>,
    on_item_click: Option<ClickHandler>,
}

impl BreadcrumbBar {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            items: Vec::new(),
            on_item_click: None,
        }
    }

    pub fn items(mut self, items: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.items = items.into_iter().map(Into::into).collect();
        self
    }

    /// Called with the clicked item's index in [`BreadcrumbBar::items`].
    pub fn on_item_click(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_item_click = Some(Rc::new(handler));
        self
    }
}

/// The width the bar was last given, read back by a probe in its prepaint.
#[derive(Default)]
struct Probe {
    width: Option<Pixels>,
}

/// Everything the items paint with, resolved from the theme for one frame.
#[derive(Clone)]
struct Palette {
    id: ElementId,
    family: SharedString,
    symbol: SharedString,
    font_size: Pixels,
    chevron_size: Pixels,
    chevron_padding: [Pixels; 2],
    radius: Pixels,
    normal: Hsla,
    hover: Hsla,
    pressed: Hsla,
    current: Hsla,
    focus: Vec<BoxShadow>,
}

/// BreadcrumbLayout::MeasureOverride, in item indices. Returns the first item
/// still shown when the leading ones collapse into the ellipsis, or `None` when
/// everything fits. `ancestors` are every item but the last.
fn collapse(ancestors: &[f32], last: f32, ellipsis: f32, available: f32) -> Option<usize> {
    let widths: Vec<f32> = ancestors.iter().map(|w| w.min(available)).collect();
    let ancestors_w: f32 = widths.iter().sum();
    if !(ancestors_w > ellipsis && ancestors_w + last > available) {
        return None;
    }
    let mut accumulated = last + ellipsis;
    for (index, w) in widths.iter().enumerate().rev() {
        if accumulated + w > available {
            return Some(index + 1);
        }
        accumulated += w;
    }
    Some(0)
}

fn text_width(window: &Window, text: SharedString, font: Font, size: Pixels) -> f32 {
    let run = TextRun {
        len: text.len(),
        font,
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window.text_system().shape_line(text, size, &[run], None).width.as_f32()
}

fn state_color(palette: &Palette, state: CommonState) -> Hsla {
    match state {
        CommonState::Pressed => palette.pressed,
        CommonState::PointerOver => palette.hover,
        _ => palette.normal,
    }
}

fn chevron(palette: &Palette) -> AnyElement {
    div()
        .flex_shrink_0()
        .pl(palette.chevron_padding[0])
        .pr(palette.chevron_padding[1])
        .font_family(palette.symbol.clone())
        .text_size(palette.chevron_size)
        .text_color(palette.normal)
        .child(CHEVRON)
        .into_any_element()
}

fn crumb(
    index: usize,
    label: SharedString,
    handler: Option<ClickHandler>,
    palette: &Palette,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id = ElementId::NamedChild(Arc::new(palette.id.clone()), format!("item-{index}").into());
    let visual = VisualState::of(&id, window, cx);
    let fg = state_color(palette, visual.read(cx).common(false));
    let button = base::Button::new(id)
        .accessibility_label(label.clone())
        .when_some(handler, |b, h| b.on_click(move |_, w, cx| h(index, w, cx)))
        .relative()
        .flex()
        .items_center()
        .h(px(ITEM_HEIGHT))
        .px(px(ITEM_PADDING_X))
        .rounded(palette.radius)
        .whitespace_nowrap()
        .font_family(palette.family.clone())
        .text_size(palette.font_size)
        .line_height(px(LINE_HEIGHT))
        .text_color(fg)
        .focus_visible(|s| s.shadow(palette.focus.clone()))
        .child(label);
    let button = track_pointer(button, &visual);
    div()
        .flex()
        .items_center()
        .h(px(ITEM_HEIGHT))
        .flex_shrink_0()
        .child(button)
        .child(chevron(palette))
        .into_any_element()
}

fn ellipsis(
    hidden: Vec<(usize, SharedString)>,
    handler: Option<ClickHandler>,
    palette: &Palette,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id = ElementId::NamedChild(Arc::new(palette.id.clone()), "ellipsis".into());
    let visual = VisualState::of(&id, window, cx);
    let fg = state_color(palette, visual.read(cx).common(false));
    let state = crate::flyout::state(&id, window, cx);
    let toggle = state.clone();
    let button = base::Button::new(id.clone())
        .accessibility_label("Ellipsis")
        .on_click(move |_, w, cx| crate::flyout::toggle(&toggle, w, cx))
        .relative()
        .flex()
        .items_center()
        .h(px(ITEM_HEIGHT))
        .px(px(ITEM_PADDING_X))
        .rounded(palette.radius)
        .font_family(palette.symbol.clone())
        .text_size(palette.font_size)
        .text_color(fg)
        .focus_visible(|s| s.shadow(palette.focus.clone()))
        .child(div().px(px(ELLIPSIS_PADDING)).child(ELLIPSIS));
    let button = track_pointer(button, &visual);
    let rows: Vec<MenuFlyoutItem> = hidden
        .into_iter()
        .map(|(index, label)| {
            let handler = handler.clone();
            MenuFlyoutItem::new(label).on_click(move |w, cx| {
                if let Some(handler) = handler.as_ref() {
                    handler(index, w, cx);
                }
            })
        })
        .collect();
    let trigger = crate::flyout::host(
        button.into_any_element(),
        &id,
        MenuFlyout::new().items(rows).into(),
        state,
        window,
        cx,
    );
    div()
        .flex()
        .items_center()
        .h(px(ITEM_HEIGHT))
        .flex_shrink_0()
        .child(trigger)
        .child(chevron(palette))
        .into_any_element()
}

impl RenderOnce for BreadcrumbBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let probe = window.use_keyed_state(
            ElementId::NamedChild(Arc::new(self.id.clone()), "winui-breadcrumb-bar".into()),
            cx,
            |_, _| Probe::default(),
        );
        let available = probe.read(cx).width;
        let palette = {
            let theme = cx.winui();
            let [chevron_left, _, chevron_right, _] = theme.edges(keys::BREADCRUMB_BAR_CHEVRON_PADDING);
            let focus = crate::button::focus_ring(
                theme.color(keys::FOCUS_STROKE_COLOR_OUTER),
                theme.color(keys::FOCUS_STROKE_COLOR_INNER),
            );
            Palette {
                id: self.id.clone(),
                family: theme.font_family.clone(),
                symbol: theme.symbol_font(),
                font_size: px(theme.number(keys::BREADCRUMB_BAR_ITEM_THEME_FONT_SIZE)),
                chevron_size: px(theme.number(keys::BREADCRUMB_BAR_CHEVRON_FONT_SIZE)),
                chevron_padding: [chevron_left, chevron_right],
                radius: theme.radius(keys::CONTROL_CORNER_RADIUS),
                normal: theme.color(keys::BREADCRUMB_BAR_NORMAL_FOREGROUND_BRUSH),
                hover: theme.color(keys::BREADCRUMB_BAR_HOVER_FOREGROUND_BRUSH),
                pressed: theme.color(keys::BREADCRUMB_BAR_PRESSED_FOREGROUND_BRUSH),
                current: theme.color(keys::BREADCRUMB_BAR_CURRENT_NORMAL_FOREGROUND_BRUSH),
                focus,
            }
        };

        let count = self.items.len();
        let text_font: Font = font(palette.family.clone());
        let symbol_font: Font = font(palette.symbol.clone());
        let chevron_w = text_width(window, CHEVRON.into(), symbol_font.clone(), palette.chevron_size)
            + palette.chevron_padding[0].as_f32()
            + palette.chevron_padding[1].as_f32();
        let label_w = |label: &SharedString| text_width(window, label.clone(), text_font.clone(), palette.font_size);
        let ancestors: Vec<f32> = self
            .items
            .iter()
            .take(count.saturating_sub(1))
            .map(|label| label_w(label) + 2. * ITEM_PADDING_X + chevron_w)
            .collect();
        let last = self.items.last().map_or(0., |label| label_w(label) + 2. * ITEM_PADDING_X);
        let ellipsis_w =
            text_width(window, ELLIPSIS.into(), symbol_font, palette.font_size) + 2. * (ITEM_PADDING_X + ELLIPSIS_PADDING) + chevron_w;
        let first = available.and_then(|w| collapse(&ancestors, last, ellipsis_w, w.as_f32()));

        let probe_state = probe.clone();
        let probe_canvas = canvas(
            move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
                let width = Some(bounds.size.width);
                if probe_state.read(cx).width != width {
                    probe_state.update(cx, |p, _| p.width = width);
                    window.refresh();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0();

        // the items sit in an absolute layer so their width never sizes the bar: the probe
        // must read the width the bar is given, or nothing would ever collapse
        let root = div().relative().w_full().min_w_0().h(px(ITEM_HEIGHT)).overflow_hidden().child(probe_canvas);
        if count == 0 {
            return root;
        }
        let mut row = div().absolute().top_0().left_0().h_full().flex().items_center();
        let handler = self.on_item_click.clone();
        if let Some(shown_from) = first {
            // nearest first, as WinUI's flyout lists them
            let hidden = (0..shown_from).rev().map(|i| (i, self.items[i].clone())).collect();
            row = row.child(ellipsis(hidden, handler.clone(), &palette, window, cx));
        }
        for (index, label) in self.items.iter().enumerate().skip(first.unwrap_or(0)) {
            let element = if index + 1 == count {
                div()
                    .flex()
                    .items_center()
                    .h(px(ITEM_HEIGHT))
                    .px(px(ITEM_PADDING_X))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .font_family(palette.family.clone())
                    .text_size(palette.font_size)
                    .line_height(px(LINE_HEIGHT))
                    .text_color(palette.current)
                    .child(label.clone())
                    .into_any_element()
            } else {
                crumb(index, label.clone(), handler.clone(), &palette, window, cx)
            };
            row = row.child(element);
        }
        root.child(row)
    }
}
