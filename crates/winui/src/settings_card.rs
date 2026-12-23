//! The Windows Community Toolkit's `SettingsCard` and `SettingsExpander`: the
//! rows of Windows 11 Settings and of WinUI Gallery's settings page.

use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, ElementId, InteractiveElement as _, IntoElement, ParentElement, Pixels, RenderOnce,
    SharedString, StatefulInteractiveElement as _, Styled, Window, canvas, div, px,
};

use crate::ActiveWinUiTheme as _;
use crate::Expander;
use crate::tokens::keys;
use crate::visual::{CommonState, VisualState, track_pointer};

// SettingsCard.xaml and SettingsExpander.xaml
const MIN_HEIGHT: f32 = 68.;
const PADDING: f32 = 16.;
const ICON_SIZE: f32 = 20.;
const ICON_MARGIN: (f32, f32) = (2., 20.);
const HEADER_MARGIN: f32 = 24.;
const DESCRIPTION_SIZE: f32 = 12.;
const ACTION_ICON_SIZE: f32 = 13.;
const ACTION_ICON_MARGIN: f32 = 14.;
const VERTICAL_SPACING: f32 = 8.;
// SettingsCardWrapThreshold / SettingsCardWrapNoIconThreshold
const WRAP_THRESHOLD: f32 = 476.;
const WRAP_NO_ICON_THRESHOLD: f32 = 286.;
const EXPANDER_HEADER_PADDING: [f32; 4] = [16., 16., 4., 16.];
const ITEM_MIN_HEIGHT: f32 = 52.;
const ITEM_PADDING: [f32; 4] = [58., 8., 44., 8.];
const CLICKABLE_ITEM_PADDING_RIGHT: f32 = 16.;
const CHEVRON_RIGHT: &str = "\u{e974}";

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

enum Icon {
    Glyph(SharedString),
    Element(AnyElement),
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Card,
    ExpanderHeader,
    ExpanderItem,
}

/// A settings row: an icon, a header and description, and the control that
/// changes the setting on the right.
///
/// ```ignore
/// SettingsCard::new("theme")
///     .icon("\u{E790}")
///     .header("App theme")
///     .description("Select which app theme to display")
///     .child(ComboBox::new(&theme).items(["Light", "Dark", "Use system setting"]))
/// ```
#[derive(IntoElement)]
pub struct SettingsCard {
    id: ElementId,
    header: Option<AnyElement>,
    description: Option<AnyElement>,
    icon: Option<Icon>,
    action_icon: Option<SharedString>,
    content: Vec<AnyElement>,
    content_below: bool,
    on_click: Option<ClickHandler>,
    disabled: bool,
    kind: Kind,
}

impl SettingsCard {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            header: None,
            description: None,
            icon: None,
            action_icon: None,
            content: Vec::new(),
            content_below: false,
            on_click: None,
            disabled: false,
            kind: Kind::Card,
        }
    }

    pub fn header(mut self, header: impl IntoElement) -> Self {
        self.header = Some(header.into_any_element());
        self
    }

    /// Caption-size secondary text under the header (or a hyperlink button).
    pub fn description(mut self, description: impl IntoElement) -> Self {
        self.description = Some(description.into_any_element());
        self
    }

    /// `HeaderIcon` as a glyph from the symbol font, e.g. `"\u{E790}"`.
    pub fn icon(mut self, glyph: impl Into<SharedString>) -> Self {
        self.icon = Some(Icon::Glyph(glyph.into()));
        self
    }

    /// `HeaderIcon` as any element (an app logo, say), shown at 20x20.
    pub fn icon_element(mut self, icon: impl IntoElement) -> Self {
        self.icon = Some(Icon::Element(icon.into_any_element()));
        self
    }

    /// The glyph on the right of a clickable card; a chevron by default.
    pub fn action_icon(mut self, glyph: impl Into<SharedString>) -> Self {
        self.action_icon = Some(glyph.into());
        self
    }

    /// `ContentAlignment="Vertical"`: the content goes under the header, left aligned.
    pub fn content_below(mut self, below: bool) -> Self {
        self.content_below = below;
        self
    }

    /// `IsClickEnabled`: the whole card is a button.
    pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl ParentElement for SettingsCard {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.content.extend(elements)
    }
}

impl RenderOnce for SettingsCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let clickable = self.on_click.is_some();
        let visual = VisualState::of(&self.id, window, cx);
        let state = visual.read(cx).common(self.disabled);
        let state = if clickable || state == CommonState::Disabled { state } else { CommonState::Normal };
        let width = window.use_keyed_state(ElementId::NamedChild(Arc::new(self.id.clone()), "winui-settings-width".into()), cx, |_, _| 0f32);
        let t = cx.winui();
        let symbol = t.symbol_font();
        // the pointer-over border is ControlElevationBorderBrush, a gradient; drawn flat
        let (bg, border, fg) = match state {
            CommonState::Disabled => {
                (keys::CARD_BACKGROUND_FILL_COLOR_DEFAULT, keys::CARD_STROKE_COLOR_DEFAULT, keys::TEXT_FILL_COLOR_DISABLED)
            }
            CommonState::Pressed => {
                (keys::CONTROL_FILL_COLOR_TERTIARY, keys::CONTROL_STROKE_COLOR_DEFAULT, keys::TEXT_FILL_COLOR_SECONDARY)
            }
            CommonState::PointerOver => {
                (keys::CONTROL_FILL_COLOR_SECONDARY, keys::CONTROL_STROKE_COLOR_DEFAULT, keys::TEXT_FILL_COLOR_PRIMARY)
            }
            CommonState::Normal => {
                (keys::CARD_BACKGROUND_FILL_COLOR_DEFAULT, keys::CARD_STROKE_COLOR_DEFAULT, keys::TEXT_FILL_COLOR_PRIMARY)
            }
        };
        let description_fg =
            t.color(if state == CommonState::Disabled { keys::TEXT_FILL_COLOR_DISABLED } else { keys::TEXT_FILL_COLOR_SECONDARY });
        let [pl, pt, pr, pb] = match self.kind {
            Kind::Card => [PADDING; 4],
            // the expander's own header padding supplies the left
            Kind::ExpanderHeader => [0., EXPANDER_HEADER_PADDING[1], EXPANDER_HEADER_PADDING[2], EXPANDER_HEADER_PADDING[3]],
            Kind::ExpanderItem => {
                [ITEM_PADDING[0], ITEM_PADDING[1], if clickable { CLICKABLE_ITEM_PADDING_RIGHT } else { ITEM_PADDING[2] }, ITEM_PADDING[3]]
            }
        };
        let min_h = match self.kind {
            Kind::Card => MIN_HEIGHT,
            // inside the expander header's 1px border
            Kind::ExpanderHeader => MIN_HEIGHT - 2.,
            Kind::ExpanderItem => ITEM_MIN_HEIGHT,
        };

        // the toolkit's RightWrapped states: a narrow card puts its content under
        // the header, and a narrower one drops the icon too; read from last frame
        let w = *width.read(cx);
        let has_content = !self.content.is_empty();
        let wrap = has_content && !self.content_below && w > 0. && w < WRAP_THRESHOLD;
        let no_icon = wrap && w < WRAP_NO_ICON_THRESHOLD;
        let probe = canvas(
            move |bounds: Bounds<Pixels>, window, cx| {
                let now = bounds.size.width.as_f32();
                if *width.read(cx) != now {
                    width.update(cx, |w, _| *w = now);
                    window.request_animation_frame();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();

        let has_icon = self.icon.is_some() && !no_icon;
        let icon = self.icon.filter(|_| !no_icon).map(|icon| {
            div()
                .flex_none()
                .size(px(ICON_SIZE))
                .ml(px(ICON_MARGIN.0))
                .mr(px(ICON_MARGIN.1))
                .flex()
                .items_center()
                .justify_center()
                .child(match icon {
                    Icon::Glyph(glyph) => {
                        div().font_family(symbol.clone()).text_size(px(ICON_SIZE)).line_height(px(ICON_SIZE)).child(glyph).into_any_element()
                    }
                    Icon::Element(element) => element,
                })
        });
        let header = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .mr(px(if wrap { 0. } else { HEADER_MARGIN }))
            .when_some(self.header, |d, h| d.child(div().text_size(px(14.)).line_height(px(20.)).child(h)))
            .when_some(self.description, |d, h| {
                d.child(div().text_size(px(DESCRIPTION_SIZE)).line_height(px(16.)).text_color(description_fg).child(h))
            });
        let content = div().flex().items_center().children(self.content);
        let action = clickable.then(|| {
            div()
                .flex_none()
                .ml(px(ACTION_ICON_MARGIN))
                .font_family(symbol.clone())
                .text_size(px(ACTION_ICON_SIZE))
                .line_height(px(ACTION_ICON_SIZE))
                .child(self.action_icon.unwrap_or(CHEVRON_RIGHT.into()))
        });
        let below = self.content_below && has_content;
        let (beside, under) = match (has_content, below) {
            (false, _) => (None, None),
            (true, false) if wrap => (None, Some(content.justify_start())),
            (true, false) => (Some(content.flex_none().justify_end()), None),
            (true, true) => (None, Some(content.flex_col().items_start())),
        };
        let row = div()
            .flex()
            .items_center()
            .children(icon)
            .child(header)
            .children(beside)
            .children(action);

        let root = div()
            .id(self.id)
            .relative()
            .flex()
            .flex_col()
            .justify_center()
            .min_h(px(min_h))
            .pl(px(pl))
            .pt(px(pt))
            .pr(px(pr))
            .pb(px(pb))
            .text_color(t.color(fg))
            .child(probe)
            .child(row)
            .when_some(under, |d, content| {
                let indent = if has_icon { ICON_MARGIN.0 + ICON_SIZE + ICON_MARGIN.1 } else { 0. };
                d.child(div().mt(px(VERTICAL_SPACING)).pl(px(indent)).child(content))
            });
        let root = match self.kind {
            Kind::Card => root.rounded(t.radius(keys::CONTROL_CORNER_RADIUS)).bg(t.color(bg)).border_1().border_color(t.color(border)),
            Kind::ExpanderHeader => root,
            Kind::ExpanderItem => root.bg(t.color(bg)).border_t_1().border_color(t.color(keys::CARD_STROKE_COLOR_DEFAULT)),
        };
        match (self.on_click, self.disabled) {
            (Some(handler), false) => track_pointer(root.cursor_pointer().on_click(move |e, window, cx| handler(e, window, cx)), &visual)
                .into_any_element(),
            _ => root.into_any_element(),
        }
    }
}

/// A [`SettingsCard`] that expands to show more settings cards under it.
///
/// ```ignore
/// SettingsExpander::new("sound")
///     .icon("\u{EC4F}")
///     .header("Sound")
///     .child(ToggleSwitch::new("sound-on"))
///     .item(SettingsCard::new("spatial").header("Enable Spatial Audio"))
/// ```
#[derive(IntoElement)]
pub struct SettingsExpander {
    id: ElementId,
    card: SettingsCard,
    items: Vec<SettingsCard>,
    default_expanded: bool,
}

impl SettingsExpander {
    pub fn new(id: impl Into<ElementId>) -> Self {
        let id = id.into();
        let card = SettingsCard { kind: Kind::ExpanderHeader, ..SettingsCard::new(ElementId::NamedChild(std::sync::Arc::new(id.clone()), "header".into())) };
        Self { id, card, items: Vec::new(), default_expanded: false }
    }

    pub fn header(mut self, header: impl IntoElement) -> Self {
        self.card = self.card.header(header);
        self
    }

    pub fn description(mut self, description: impl IntoElement) -> Self {
        self.card = self.card.description(description);
        self
    }

    pub fn icon(mut self, glyph: impl Into<SharedString>) -> Self {
        self.card = self.card.icon(glyph);
        self
    }

    pub fn icon_element(mut self, icon: impl IntoElement) -> Self {
        self.card = self.card.icon_element(icon);
        self
    }

    /// A card shown when expanded, indented under the header.
    pub fn item(mut self, card: SettingsCard) -> Self {
        self.items.push(SettingsCard { kind: Kind::ExpanderItem, ..card });
        self
    }

    pub fn items(mut self, cards: impl IntoIterator<Item = SettingsCard>) -> Self {
        for card in cards {
            self = self.item(card);
        }
        self
    }

    pub fn default_expanded(mut self, expanded: bool) -> Self {
        self.default_expanded = expanded;
        self
    }
}

impl ParentElement for SettingsExpander {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.card.extend(elements)
    }
}

impl RenderOnce for SettingsExpander {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        Expander::new(self.id)
            .header(self.card)
            .default_expanded(self.default_expanded)
            .content_padding(px(0.))
            .child(div().flex().flex_col().children(self.items))
    }
}
