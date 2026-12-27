use std::rc::Rc;
use std::sync::Arc;

use web_time::Instant;

use gpui_kit::base::{self, Disableable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, Entity, FocusHandle, Hsla, InteractiveElement, IntoElement, KeyboardClickEvent, Keystroke,
    ParentElement, Refineable as _, RenderOnce, SharedString, StatefulInteractiveElement as _, StyleRefinement, Styled, Subscription,
    Window, px,
};

use crate::ActiveWinUiTheme as _;
use crate::WinUiTheme;
use crate::command_bar::CommandBarDefaultLabelPosition as LabelPosition;
use crate::tokens::keys;
use crate::visual::{CommonState, VisualState, focus_rect, motion_ms, track_pointer};
use crate::zoom::div;

// DefaultAppBarButtonStyle: a 68px wide button, icon above the label.
const WIDTH: f32 = 68.;
// AppBarThemeMinHeight (CommandBar_themeresources.xaml).
pub(crate) const MIN_HEIGHT: f32 = 64.;
// A closed Compact CommandBar's height (AppBarThemeCompactHeight): icons only.
pub(crate) const COMPACT_HEIGHT: f32 = 48.;
// The inner border's margin, 2,6,2,6 (AppBarButtonInnerBorderMargin), and 2,6,2,22 when compact.
const INSET_X: f32 = 2.;
const INSET_Y: f32 = 6.;
const COMPACT_INSET_BOTTOM: f32 = 22.;
// AppBarButtonContentHeight (generic.xaml); the icon's Viewbox scales into it.
const ICON_SIZE: f32 = 16.;
// AppBarButtonLabelFontSize, and a 12px Segoe UI line box.
const LABEL_SIZE: f32 = 12.;
const LABEL_LINE: f32 = 16.;
// The flyout chevron: AppBarButtonFlyoutGlyph in AppBarButtonSubItemChevronFontSize,
// placed in the column past the content (its -23 left margin).
const CHEVRON_GLYPH: &str = "\u{e974}";
const CHEVRON_SIZE: f32 = 8.;
const CHEVRON_LEFT: f32 = 46.5;
const CHEVRON_TOP: f32 = 20.;
// BrushTransition on the background, 0:0:0.083.
const BACKGROUND_MS: u32 = 83;

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
type ToggleHandler = Rc<dyn Fn(&bool, &mut Window, &mut App)>;
type StateHandler = Rc<dyn Fn(&Option<bool>, &mut Window, &mut App)>;

/// A keyboard accelerator: the keystroke and the text shown for it.
#[derive(Clone)]
pub(crate) struct Accelerator {
    pub(crate) keystroke: Option<Keystroke>,
    pub(crate) text: SharedString,
}

impl Accelerator {
    fn parse(source: &str) -> Option<Self> {
        let keystroke = Keystroke::parse_with_os(source, gpui_kit::OperatingSystem::Windows).ok()?;
        let mut text = String::new();
        let m = keystroke.modifiers;
        for (on, name) in [(m.control, "Ctrl+"), (m.alt, "Alt+"), (m.shift, "Shift+"), (m.platform, "Win+")] {
            if on {
                text.push_str(name);
            }
        }
        let mut key = keystroke.key.chars();
        if let Some(first) = key.next() {
            text.extend(first.to_uppercase());
            text.push_str(key.as_str());
        }
        Some(Self {
            keystroke: Some(keystroke),
            text: text.into(),
        })
    }
}

type Invoke = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Default)]
struct Accelerators {
    list: Vec<(Keystroke, Invoke)>,
    subscription: Option<Subscription>,
}

/// Runs a command when its accelerator is pressed anywhere in the window, for
/// as long as `owner` is rendered.
pub(crate) fn listen(owner: &ElementId, list: Vec<(Keystroke, Invoke)>, window: &mut Window, cx: &mut App) {
    let key = ElementId::NamedChild(Arc::new(owner.clone()), "winui-accelerators".into());
    let state = window.use_keyed_state(key, cx, |_, _| Accelerators::default());
    let handle = window.window_handle();
    state.update(cx, |s, cx| {
        let wanted = !list.is_empty();
        s.list = list;
        if wanted && s.subscription.is_none() {
            s.subscription = Some(cx.observe_keystrokes(move |s, event, window, cx| {
                // a text box that used the key has resolved it to an action
                if event.action.is_some() || window.window_handle() != handle {
                    return;
                }
                let pressed = &event.keystroke;
                let found = s
                    .list
                    .iter()
                    .find(|(k, _)| k.key == pressed.key && k.modifiers == pressed.modifiers);
                if let Some(invoke) = found.map(|(_, invoke)| invoke.clone()) {
                    window.defer(cx, move |window, cx| invoke(window, cx));
                }
            }));
        }
    });
}

pub(crate) fn keyboard_click() -> ClickEvent {
    ClickEvent::Keyboard(KeyboardClickEvent::default())
}

/// A WinUI 3 app bar button: an icon over a label, in WinUI's AppBarButton
/// template. Outside a CommandBar it is the 68px wide default layout.
#[derive(IntoElement)]
pub struct AppBarButton {
    pub(crate) id: ElementId,
    pub(crate) label: Option<SharedString>,
    pub(crate) icon: Option<SharedString>,
    pub(crate) content: Option<AnyElement>,
    pub(crate) disabled: bool,
    pub(crate) accessibility_label: Option<SharedString>,
    pub(crate) on_click: Option<ClickHandler>,
    pub(crate) flyout: Option<crate::AnyFlyout>,
    compact: bool,
    pub(crate) label_position: LabelPosition,
    pub(crate) accelerator: Option<Accelerator>,
    pub(crate) focus: Option<FocusHandle>,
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
            label_position: LabelPosition::Bottom,
            accelerator: None,
            focus: None,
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

    /// `IsCompact`: the icon alone.
    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }

    /// A `KeyboardAccelerator` in gpui's keystroke syntax, e.g. `"ctrl-i"`: it
    /// invokes the button from anywhere in the window.
    pub fn keyboard_accelerator(mut self, keystroke: &str) -> Self {
        self.accelerator = Accelerator::parse(keystroke);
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
        let focus = self.focus.unwrap_or_else(|| focus_handle(&self.id, window, cx));
        let flyout = self.flyout.map(|menu| (menu, crate::flyout::state(&self.id, window, cx)));
        let toggle = flyout.as_ref().map(|(_, state)| state.clone());
        let on_click = self.on_click;
        if let Some(keystroke) = self.accelerator.as_ref().and_then(|a| a.keystroke.clone())
            && !self.disabled
        {
            let on_click = on_click.clone();
            let toggle = toggle.clone();
            let invoke: Invoke = Rc::new(move |w, cx| {
                if let Some(state) = toggle.as_ref() {
                    crate::flyout::toggle(state, w, cx);
                }
                if let Some(on_click) = on_click.as_ref() {
                    on_click(&keyboard_click(), w, cx);
                }
            });
            listen(&self.id, vec![(keystroke, invoke)], window, cx);
        }
        let face = Face {
            label: self.label.clone(),
            icon: self.icon,
            content: self.content,
            chevron: flyout.is_some(),
            compact: self.compact,
            position: self.label_position,
            focused: focus.is_focused(window) && window.last_input_was_keyboard(),
        };
        let tip = self.accelerator.map(|a| match &self.label {
            Some(label) => SharedString::from(format!("{label} ({})", a.text)),
            None => a.text,
        });
        let base = base::Button::new(self.id.clone())
            .disabled(self.disabled)
            .track_focus(&focus)
            .when_some(self.accessibility_label.or_else(|| self.label.clone()), |b, label| {
                b.accessibility_label(label)
            })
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
        if let Some(tip) = tip {
            base = base.tooltip(crate::tool_tip(tip));
        }
        base.style().refine(&self.style);
        match flyout {
            Some((flyout, state)) => crate::flyout::host(base.into_any_element(), &self.id, flyout, state, window, cx),
            None => base.into_any_element(),
        }
    }
}

fn focus_handle(id: &ElementId, window: &mut Window, cx: &mut App) -> FocusHandle {
    let key = ElementId::NamedChild(Arc::new(id.clone()), "winui-app-bar-focus".into());
    window
        .use_keyed_state(key, cx, |_, cx| cx.focus_handle().tab_stop(true))
        .read(cx)
        .clone()
}

/// A WinUI 3 app bar toggle button: an [`AppBarButton`] that stays checked,
/// in WinUI's AppBarToggleButton template (accent fill while checked).
#[derive(IntoElement)]
pub struct AppBarToggleButton {
    pub(crate) id: ElementId,
    pub(crate) label: Option<SharedString>,
    pub(crate) icon: Option<SharedString>,
    pub(crate) content: Option<AnyElement>,
    pub(crate) checked: bool,
    three_state: bool,
    pub(crate) indeterminate: bool,
    pub(crate) disabled: bool,
    pub(crate) accessibility_label: Option<SharedString>,
    pub(crate) on_click: Option<ToggleHandler>,
    pub(crate) on_state_change: Option<StateHandler>,
    compact: bool,
    pub(crate) label_position: LabelPosition,
    pub(crate) accelerator: Option<Accelerator>,
    pub(crate) focus: Option<FocusHandle>,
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
            label_position: LabelPosition::Bottom,
            accelerator: None,
            focus: None,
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

    /// `IsCompact`: the icon alone.
    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }

    /// A `KeyboardAccelerator` in gpui's keystroke syntax, e.g. `"ctrl-b"`: it
    /// toggles the button from anywhere in the window.
    pub fn keyboard_accelerator(mut self, keystroke: &str) -> Self {
        self.accelerator = Accelerator::parse(keystroke);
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

    /// What a click or an accelerator does: reports the next `IsChecked`.
    pub(crate) fn toggle_action(&self) -> Option<Invoke> {
        // ToggleButton::OnToggle: unchecked -> checked -> indeterminate (three-state only) -> unchecked
        let next = match (self.indeterminate, self.checked) {
            (true, _) => Some(false),
            (false, false) => Some(true),
            (false, true) => (!self.three_state).then_some(false),
        };
        let (on_click, on_state) = (self.on_click.clone(), self.on_state_change.clone());
        (on_click.is_some() || on_state.is_some()).then(|| {
            Rc::new(move |w: &mut Window, cx: &mut App| {
                if let Some(on_click) = on_click.as_ref() {
                    on_click(&next.unwrap_or(false), w, cx);
                }
                if let Some(on_state) = on_state.as_ref() {
                    on_state(&next, w, cx);
                }
            }) as Invoke
        })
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
        let focus = self.focus.clone().unwrap_or_else(|| focus_handle(&self.id, window, cx));
        let action = self.toggle_action();
        if let Some(keystroke) = self.accelerator.as_ref().and_then(|a| a.keystroke.clone())
            && let Some(action) = action.clone()
            && !self.disabled
        {
            listen(&self.id, vec![(keystroke, action)], window, cx);
        }
        let tip = self.accelerator.map(|a| match &self.label {
            Some(label) => SharedString::from(format!("{label} ({})", a.text)),
            None => a.text,
        });
        let face = Face {
            label: self.label.clone(),
            icon: self.icon,
            content: self.content,
            chevron: false,
            compact: self.compact,
            position: self.label_position,
            focused: focus.is_focused(window) && window.last_input_was_keyboard(),
        };
        let toggle = base::Toggle::new(self.id.clone())
            .pressed(checked)
            .disabled(self.disabled)
            .track_focus(&focus)
            .when_some(self.accessibility_label.or_else(|| self.label.clone()), |t, label| {
                t.accessibility_label(label)
            })
            .when_some(action, |t, action| t.on_change(move |_, _, w, cx| action(w, cx)));
        let mut toggle = track_pointer(dress(toggle, &paint, face, cx), &visual);
        if let Some(tip) = tip {
            toggle = toggle.tooltip(crate::tool_tip(tip));
        }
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
pub(crate) struct Paint {
    pub(crate) bg: Hsla,
    pub(crate) fg: Hsla,
    pub(crate) chevron: Hsla,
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
    position: LabelPosition,
    focused: bool,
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
pub(crate) fn states(toggle: bool, checked: bool, common: CommonState, t: &WinUiTheme) -> Paint {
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
            Pressed => (
                keys::ACCENT_FILL_COLOR_TERTIARY_BRUSH,
                keys::TEXT_ON_ACCENT_FILL_COLOR_SECONDARY,
                None,
            ),
            Disabled => (keys::ACCENT_FILL_COLOR_DISABLED, keys::TEXT_ON_ACCENT_FILL_COLOR_DISABLED, None),
        };
        return Paint {
            bg: t.color(bg),
            fg: t.color(fg),
            chevron: t.color(fg),
            border: border.map(|key| t.color(key)),
            inset: 0.,
        };
    }
    let (bg, fg, chevron) = match common {
        Normal => (
            keys::SUBTLE_FILL_COLOR_TRANSPARENT,
            keys::TEXT_FILL_COLOR_PRIMARY,
            keys::TEXT_FILL_COLOR_SECONDARY,
        ),
        PointerOver => (
            keys::SUBTLE_FILL_COLOR_SECONDARY,
            keys::TEXT_FILL_COLOR_PRIMARY,
            keys::TEXT_FILL_COLOR_SECONDARY,
        ),
        Pressed => (
            keys::SUBTLE_FILL_COLOR_TERTIARY,
            keys::TEXT_FILL_COLOR_SECONDARY,
            keys::TEXT_FILL_COLOR_TERTIARY,
        ),
        Disabled => (
            keys::SUBTLE_FILL_COLOR_DISABLED,
            keys::TEXT_FILL_COLOR_DISABLED,
            keys::TEXT_FILL_COLOR_DISABLED,
        ),
    };
    Paint {
        bg: t.color(bg),
        fg: t.color(fg),
        chevron: t.color(chevron),
        border: None,
        inset: if toggle { 1. } else { 0. },
    }
}

/// Lays out the template's parts inside `element` and paints its fill and border.
fn dress<E: Styled + ParentElement + InteractiveElement + IntoElement>(element: E, paint: &Paint, face: Face, cx: &App) -> E {
    let t = cx.winui();
    let radius = t.radius(keys::CONTROL_CORNER_RADIUS);
    let font = t.font_family.clone();
    let symbol = t.symbol_font();

    let right = face.position == LabelPosition::Right;
    let collapsed = face.position == LabelPosition::Collapsed;
    // only a Bottom label has the Compact state
    let compact = face.compact && face.position == LabelPosition::Bottom;
    let bottom = if compact { COMPACT_INSET_BOTTOM } else { INSET_Y };
    let layer = |inset: f32| {
        div()
            .absolute()
            .left(px(INSET_X + inset))
            .top(px(INSET_Y + inset))
            .right(px(INSET_X + inset))
            .bottom(px(bottom + inset))
    };
    let mut layers = vec![layer(paint.inset).rounded(radius).bg(paint.bg).into_any_element()];
    if let Some(border) = paint.border {
        layers.push(layer(0.).rounded(radius).border_1().border_color(border).into_any_element());
    }
    // FocusVisualMargin -3 on the inner border
    if face.focused {
        layers.push(layer(0.).child(focus_rect([px(3.); 4], radius, cx)).into_any_element());
    }

    let icon = face.icon.map(|glyph| {
        div()
            .font_family(symbol.clone())
            .text_size(px(ICON_SIZE))
            .line_height(px(ICON_SIZE))
            .child(glyph)
            .into_any_element()
    });
    let icon_box = div()
        .flex_none()
        .h(px(ICON_SIZE))
        .flex()
        .items_center()
        .justify_center()
        .children(icon)
        .children(face.content);
    let text = div().text_size(px(LABEL_SIZE)).line_height(px(LABEL_LINE));
    let column = if right {
        // AppBarButtonContentViewboxMargin 12,16,0,10 and AppBarButtonTextLabelOnRightMargin 8,16,12,10
        div()
            .relative()
            .flex()
            .items_start()
            .min_h(px(COMPACT_HEIGHT))
            .child(icon_box.min_w(px(ICON_SIZE)).ml(px(12.)).mt(px(16.)).mb(px(10.)))
            .child(
                text.flex_none()
                    .ml(px(8.))
                    .mr(px(12.))
                    .mt(px(16.))
                    .mb(px(10.))
                    .whitespace_nowrap()
                    .children(face.label),
            )
    } else {
        // the label's wrap width is the button's width less its 2px margins
        let label = (!compact && !collapsed).then(|| text.w_full().px(px(2.)).mb(px(8.)).text_center().children(face.label));
        div()
            .relative()
            .w_full()
            .min_h(px(if collapsed { COMPACT_HEIGHT } else { MIN_HEIGHT }))
            .flex()
            .flex_col()
            .items_center()
            .child(icon_box.w_full().mt(px(16.)).mb(px(2.)))
            .children(label)
    };

    let chevron = face.chevron.then(|| {
        div()
            .absolute()
            .top(px(CHEVRON_TOP))
            // AppBarButtonSubItemChevronLabelOnRightMargin -7,20,12,0 leaves its column 13px wide
            .map(|d| if right { d.right(px(12.)) } else { d.left(px(CHEVRON_LEFT)) })
            .font_family(symbol)
            .text_size(px(CHEVRON_SIZE))
            .line_height(px(CHEVRON_SIZE))
            .text_color(paint.chevron)
            .child(CHEVRON_GLYPH)
    });

    element
        .relative()
        .flex_none()
        .when(!right, |e| e.w(px(WIDTH)))
        .when(right && face.chevron, |e| e.pr(px(13.)))
        .text_color(paint.fg)
        .font_family(font)
        .text_size(px(LABEL_SIZE))
        .children(layers)
        .child(column)
        .when_some(chevron, |e, c| e.child(c))
}
