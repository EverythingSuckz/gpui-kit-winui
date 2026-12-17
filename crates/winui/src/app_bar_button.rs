use std::rc::Rc;

use web_time::Instant;

use gpui_kit::base::{self, Disableable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, BoxShadow, ClickEvent, ElementId, Entity, Hsla, InteractiveElement, IntoElement, ParentElement, Refineable as _,
    RenderOnce, SharedString, StyleRefinement, Styled, Window, div, point, px,
};

use crate::ActiveWinUiTheme as _;
use crate::WinUiTheme;
use crate::tokens::keys;
use crate::visual::{CommonState, VisualState, motion_ms, track_pointer};

// DefaultAppBarButtonStyle: a 68px wide button, icon above the label.
const WIDTH: f32 = 68.;
// AppBarThemeMinHeight (CommandBar_themeresources.xaml).
pub(crate) const MIN_HEIGHT: f32 = 64.;
// A closed Compact CommandBar's height (AppBarThemeCompactHeight): icons only.
pub(crate) const COMPACT_HEIGHT: f32 = 48.;
// The inner border's margin, 2,6,2,6 (AppBarButtonInnerBorderMargin).
const INSET_X: f32 = 2.;
const INSET_Y: f32 = 6.;
// AppBarButtonContentHeight (WinUI's CommonStylesPage); the icon scales into it.
const ICON_HEIGHT: f32 = 20.;
// The size a SymbolIcon or FontIcon draws at by default.
const ICON_SIZE: f32 = 20.;
// AppBarButtonLabelFontSize, and a 12px Segoe UI line box.
const LABEL_SIZE: f32 = 12.;
const LABEL_LINE: f32 = 16.;
// The flyout chevron: AppBarButtonFlyoutGlyph in AppBarButtonSubItemChevronFontSize,
// placed in the column past the content (its -23 left margin).
const CHEVRON_GLYPH: &str = "\u{e974}";
const CHEVRON_SIZE: f32 = 8.;
const CHEVRON_LEFT: f32 = 45.;
const CHEVRON_TOP: f32 = 20.;
// BrushTransition on the background, 0:0:0.083.
const BACKGROUND_MS: u32 = 83;

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
type ToggleHandler = Rc<dyn Fn(&bool, &mut Window, &mut App)>;
type StateHandler = Rc<dyn Fn(&Option<bool>, &mut Window, &mut App)>;

/// A WinUI 3 app bar button: an icon over a label, in WinUI's AppBarButton
/// template. Outside a CommandBar it is the 68px wide default layout.
#[derive(IntoElement)]
pub struct AppBarButton {
    id: ElementId,
    label: Option<SharedString>,
    icon: Option<SharedString>,
    content: Option<AnyElement>,
    disabled: bool,
    accessibility_label: Option<SharedString>,
    pub(crate) on_click: Option<ClickHandler>,
    flyout: Option<crate::AnyFlyout>,
    compact: bool,
    style: StyleRefinement,
}

impl AppBarButton {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            label: None,
            icon: None,
            content: None,
            disabled: false,
            accessibility_label: None,
            on_click: None,
            flyout: None,
            compact: false,
            style: StyleRefinement::default(),
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// A glyph from the symbol font at the icon size, e.g. `"\u{E19F}"`.
    pub fn icon(mut self, glyph: impl Into<SharedString>) -> Self {
        self.icon = Some(glyph.into());
        self
    }

    /// Any element in the icon slot (a FontIcon, PathIcon, ...). Replaces [`AppBarButton::icon`].
    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn accessibility_label(mut self, label: impl Into<SharedString>) -> Self {
        self.accessibility_label = Some(label.into());
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    /// `IsCompact`: the icon alone, in a closed CommandBar's height.
    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }

    /// A [`crate::Flyout`] or [`crate::MenuFlyout`] the button opens on click,
    /// with WinUI's flyout chevron.
    pub fn flyout(mut self, flyout: impl Into<crate::AnyFlyout>) -> Self {
        self.flyout = Some(flyout.into());
        self
    }
}

impl Disableable for AppBarButton {
    fn disabled(self, disabled: bool) -> Self {
        AppBarButton::disabled(self, disabled)
    }
}

impl Styled for AppBarButton {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for AppBarButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let visual = VisualState::of(&self.id, window, cx);
        let paint = surface(false, false, self.disabled, &visual, window, cx);
        let flyout = self.flyout.map(|menu| (menu, crate::flyout::state(&self.id, window, cx)));
        let toggle = flyout.as_ref().map(|(_, state)| state.clone());
        let on_click = self.on_click;
        let face = Face { label: self.label.clone(), icon: self.icon, content: self.content, chevron: flyout.is_some(), compact: self.compact };
        let base = base::Button::new(self.id.clone())
            .disabled(self.disabled)
            .when_some(self.accessibility_label.or_else(|| self.label.clone()), |b, label| b.accessibility_label(label))
            .when(on_click.is_some() || toggle.is_some(), |b| {
                b.on_click(move |e, w, cx| {
                    if let Some(state) = toggle.as_ref() {
                        crate::flyout::toggle(state, w, cx);
                    }
                    if let Some(on_click) = on_click.as_ref() {
                        on_click(e, w, cx);
                    }
                })
            });
        let mut base = track_pointer(dress(base, &paint, face, cx), &visual);
        base.style().refine(&self.style);
        match flyout {
            Some((flyout, state)) => crate::flyout::host(base.into_any_element(), &self.id, flyout, state, window, cx),
            None => base.into_any_element(),
        }
    }
}

/// A WinUI 3 app bar toggle button: an [`AppBarButton`] that stays checked,
/// in WinUI's AppBarToggleButton template (accent fill while checked).
#[derive(IntoElement)]
pub struct AppBarToggleButton {
    id: ElementId,
    label: Option<SharedString>,
    icon: Option<SharedString>,
    content: Option<AnyElement>,
    checked: bool,
    three_state: bool,
    indeterminate: bool,
    disabled: bool,
    accessibility_label: Option<SharedString>,
    pub(crate) on_click: Option<ToggleHandler>,
    on_state_change: Option<StateHandler>,
    compact: bool,
    style: StyleRefinement,
}

impl AppBarToggleButton {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            label: None,
            icon: None,
            content: None,
            checked: false,
            three_state: false,
            indeterminate: false,
            disabled: false,
            accessibility_label: None,
            on_click: None,
            on_state_change: None,
            compact: false,
            style: StyleRefinement::default(),
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// A glyph from the symbol font at the icon size, e.g. `"\u{E8B1}"`.
    pub fn icon(mut self, glyph: impl Into<SharedString>) -> Self {
        self.icon = Some(glyph.into());
        self
    }

    /// Any element in the icon slot. Replaces [`AppBarToggleButton::icon`].
    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    /// `IsCompact`: the icon alone, in a closed CommandBar's height.
    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }

    /// `IsThreeState`: clicks cycle unchecked, checked, indeterminate.
    pub fn three_state(mut self, three_state: bool) -> Self {
        self.three_state = three_state;
        self
    }

    /// `IsChecked="{x:Null}"`: neither checked nor unchecked; drawn as unchecked.
    pub fn indeterminate(mut self, indeterminate: bool) -> Self {
        self.indeterminate = indeterminate;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn accessibility_label(mut self, label: impl Into<SharedString>) -> Self {
        self.accessibility_label = Some(label.into());
        self
    }

    /// Called with the new checked value when the user toggles the button.
    pub fn on_click(mut self, handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    /// Called with the new `IsChecked` (`None` = indeterminate) when the user toggles the button.
    pub fn on_state_change(mut self, handler: impl Fn(&Option<bool>, &mut Window, &mut App) + 'static) -> Self {
        self.on_state_change = Some(Rc::new(handler));
        self
    }
}

impl Disableable for AppBarToggleButton {
    fn disabled(self, disabled: bool) -> Self {
        AppBarToggleButton::disabled(self, disabled)
    }
}

impl Styled for AppBarToggleButton {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for AppBarToggleButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let visual = VisualState::of(&self.id, window, cx);
        let checked = self.checked && !self.indeterminate;
        let paint = surface(true, checked, self.disabled, &visual, window, cx);
        let face = Face { label: self.label.clone(), icon: self.icon, content: self.content, chevron: false, compact: self.compact };
        // ToggleButton::OnToggle: unchecked -> checked -> indeterminate (three-state only) -> unchecked
        let next = match (self.indeterminate, self.checked) {
            (true, _) => Some(false),
            (false, false) => Some(true),
            (false, true) => (!self.three_state).then_some(false),
        };
        let (on_click, on_state) = (self.on_click, self.on_state_change);
        let notify = on_click.is_some() || on_state.is_some();
        let toggle = base::Toggle::new(self.id.clone())
            .pressed(checked)
            .disabled(self.disabled)
            .when_some(self.accessibility_label.or_else(|| self.label.clone()), |t, label| t.accessibility_label(label))
            .when(notify, |t| {
                t.on_change(move |_, _, w, cx| {
                    if let Some(on_click) = on_click.as_ref() {
                        on_click(&next.unwrap_or(false), w, cx);
                    }
                    if let Some(on_state) = on_state.as_ref() {
                        on_state(&next, w, cx);
                    }
                })
            });
        let mut toggle = track_pointer(dress(toggle, &paint, face, cx), &visual);
        toggle.style().refine(&self.style);
        toggle
    }
}

/// The vertical rule that divides groups of app bar buttons
/// (WinUI's AppBarSeparator). It fills the height of the row it sits in.
#[derive(IntoElement, Default)]
pub struct AppBarSeparator {
    compact: bool,
    style: StyleRefinement,
}

impl AppBarSeparator {
    pub fn new() -> Self {
        Self::default()
    }

    /// `IsCompact`: as tall as a closed CommandBar.
    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }
}

impl Styled for AppBarSeparator {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for AppBarSeparator {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let colour = cx.winui().color(keys::DIVIDER_STROKE_COLOR_DEFAULT);
        // Padding 2,8,2,8 around a 1px rule; the minimum is AppBarThemeMinHeight.
        let mut rule = div()
            .flex_none()
            .flex()
            .flex_col()
            .px(px(2.))
            .py(px(8.))
            .min_h(px(if self.compact { COMPACT_HEIGHT } else { MIN_HEIGHT }))
            .child(div().w(px(1.)).flex_1().rounded(px(0.5)).bg(colour));
        rule.style().refine(&self.style);
        rule
    }
}

/// What the template draws for one state.
struct Paint {
    bg: Hsla,
    fg: Hsla,
    chevron: Hsla,
    /// The 1px checked border; `None` draws it transparent.
    border: Option<Hsla>,
    /// How far the fill stops inside the margin: the border width when
    /// `BackgroundSizing` is InnerBorderEdge (unchecked toggles), else 0.
    inset: f32,
}

/// The parts of the content: an icon glyph or element above the label, and
/// the flyout chevron.
struct Face {
    label: Option<SharedString>,
    icon: Option<SharedString>,
    content: Option<AnyElement>,
    chevron: bool,
    compact: bool,
}

/// The visual state's colours, with the background animating between states.
fn surface(toggle: bool, checked: bool, disabled: bool, visual: &Entity<VisualState>, window: &mut Window, cx: &mut App) -> Paint {
    let common = visual.read(cx).common(disabled);
    let mut paint = states(toggle, checked, common, cx.winui());
    let ms = motion_ms(BACKGROUND_MS, cx);
    let now = Instant::now();
    let (bg, animating) = visual.update(cx, |v, _| (v.color("background", paint.bg, ms, now), v.animating(now)));
    if animating {
        window.request_animation_frame();
    }
    paint.bg = bg;
    paint
}

/// AppBarButton's and AppBarToggleButton's `CommonStates` and `Checked` states.
fn states(toggle: bool, checked: bool, common: CommonState, t: &WinUiTheme) -> Paint {
    use CommonState::*;
    let checked = toggle && checked;
    if checked {
        let (bg, fg, border) = match common {
            Normal => (
                keys::ACCENT_FILL_COLOR_DEFAULT_BRUSH,
                keys::TEXT_ON_ACCENT_FILL_COLOR_PRIMARY,
                Some(keys::ACCENT_CONTROL_ELEVATION_BORDER_BRUSH),
            ),
            PointerOver => (
                keys::ACCENT_FILL_COLOR_SECONDARY_BRUSH,
                keys::TEXT_ON_ACCENT_FILL_COLOR_PRIMARY,
                Some(keys::ACCENT_CONTROL_ELEVATION_BORDER_BRUSH),
            ),
            Pressed => (keys::ACCENT_FILL_COLOR_TERTIARY_BRUSH, keys::TEXT_ON_ACCENT_FILL_COLOR_SECONDARY, None),
            Disabled => (keys::ACCENT_FILL_COLOR_DISABLED, keys::TEXT_ON_ACCENT_FILL_COLOR_DISABLED, None),
        };
        return Paint { bg: t.color(bg), fg: t.color(fg), chevron: t.color(fg), border: border.map(|key| t.color(key)), inset: 0. };
    }
    let (bg, fg, chevron) = match common {
        Normal => (keys::SUBTLE_FILL_COLOR_TRANSPARENT, keys::TEXT_FILL_COLOR_PRIMARY, keys::TEXT_FILL_COLOR_SECONDARY),
        PointerOver => (keys::SUBTLE_FILL_COLOR_SECONDARY, keys::TEXT_FILL_COLOR_PRIMARY, keys::TEXT_FILL_COLOR_SECONDARY),
        Pressed => (keys::SUBTLE_FILL_COLOR_TERTIARY, keys::TEXT_FILL_COLOR_SECONDARY, keys::TEXT_FILL_COLOR_TERTIARY),
        Disabled => (keys::SUBTLE_FILL_COLOR_DISABLED, keys::TEXT_FILL_COLOR_DISABLED, keys::TEXT_FILL_COLOR_DISABLED),
    };
    Paint { bg: t.color(bg), fg: t.color(fg), chevron: t.color(chevron), border: None, inset: if toggle { 1. } else { 0. } }
}

/// Lays out the template's parts inside `element` and paints its fill and border.
fn dress<E: Styled + ParentElement + InteractiveElement + IntoElement>(element: E, paint: &Paint, face: Face, cx: &App) -> E {
    let t = cx.winui();
    let radius = t.radius(keys::CONTROL_CORNER_RADIUS);
    let font = t.font_family.clone();
    let symbol = t.symbol_font();
    let focus = [t.color(keys::FOCUS_STROKE_COLOR_OUTER), t.color(keys::FOCUS_STROKE_COLOR_INNER)];

    let fill = paint.inset;
    let layer = |inset: f32| {
        div().absolute().left(px(INSET_X + inset)).top(px(INSET_Y + inset)).right(px(INSET_X + inset)).bottom(px(INSET_Y + inset))
    };
    let mut layers = vec![layer(fill).rounded(radius).bg(paint.bg).into_any_element()];
    if let Some(border) = paint.border {
        layers.push(layer(0.).rounded(radius).border_1().border_color(border).into_any_element());
    }

    let icon = face
        .icon
        .map(|glyph| div().font_family(symbol.clone()).text_size(px(ICON_SIZE)).line_height(px(ICON_SIZE)).child(glyph).into_any_element());
    let icon_row = div()
        .mt(px(16.))
        .mb(px(2.))
        .h(px(ICON_HEIGHT))
        .w_full()
        .flex()
        .items_center()
        .justify_center()
        .children(icon)
        .children(face.content);
    // the label's wrap width is the button's width less its 2px margins
    let label = (!face.compact).then(|| {
        div().w_full().px(px(2.)).mb(px(8.)).text_size(px(LABEL_SIZE)).line_height(px(LABEL_LINE)).text_center().children(face.label)
    });
    let height = if face.compact { COMPACT_HEIGHT } else { MIN_HEIGHT };
    let column = div().relative().w_full().min_h(px(height)).flex().flex_col().items_center().child(icon_row).children(label);

    let chevron = face.chevron.then(|| {
        div()
            .absolute()
            .left(px(CHEVRON_LEFT))
            .top(px(CHEVRON_TOP))
            .font_family(symbol)
            .text_size(px(CHEVRON_SIZE))
            .line_height(px(CHEVRON_SIZE))
            .text_color(paint.chevron)
            .child(CHEVRON_GLYPH)
    });

    element
        .relative()
        .flex_none()
        .w(px(WIDTH))
        .text_color(paint.fg)
        .font_family(font.clone())
        .text_size(px(LABEL_SIZE))
        .focus_visible(|s| s.shadow(focus_ring(focus[0], focus[1])))
        .children(layers)
        .child(column)
        .when_some(chevron, |e, c| e.child(c))
}

/// WinUI's focus rect, 3px outside the control: a 1px inner stroke, then a 2px outer one.
fn focus_ring(outer: Hsla, inner: Hsla) -> Vec<BoxShadow> {
    let ring = |spread: f32, color| BoxShadow {
        color,
        offset: point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(spread),
        inset: false,
    };
    vec![ring(3., outer), ring(1., inner)]
}
