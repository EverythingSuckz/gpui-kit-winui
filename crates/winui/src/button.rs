use std::rc::Rc;
use std::time::Duration;

use web_time::Instant;

use gpui_kit::base::{self, Disableable, Selectable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, BoxShadow, ClickEvent, ElementId, Entity, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Pixels, Refineable as _, RenderOnce, SharedString, StyleRefinement, Styled, Window, point, px,
};

use gpui_kit::StatefulInteractiveElement as _;
use crate::ActiveWinUiTheme as _;
use crate::templates::{CONTROL, Look, Override, Overrides, Template, styles};
use crate::visual::{Chrome, CommonState, VisualState, motion_ms, track_pointer};
use crate::zoom::div;

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

const PRESENTER: &str = "ContentPresenter";

/// WinUI's button styles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonVariant {
    /// `DefaultButtonStyle`.
    #[default]
    Standard,
    /// `AccentButtonStyle`, filled with the system accent.
    Accent,
    /// `SubtleButtonStyle`, transparent until hovered.
    Subtle,
    /// `DefaultHyperlinkButtonStyle`: accent text, no chrome until hovered.
    Hyperlink,
}

impl ButtonVariant {
    fn style(self) -> &'static str {
        match self {
            Self::Standard => styles::DEFAULT_BUTTON_STYLE,
            Self::Accent => styles::ACCENT_BUTTON_STYLE,
            Self::Subtle => styles::SUBTLE_BUTTON_STYLE,
            Self::Hyperlink => styles::DEFAULT_HYPERLINK_BUTTON_STYLE,
        }
    }
}

/// Variant setters. `primary` and `ghost` match gpui-component's names, so code
/// written against it keeps compiling when it switches its import to this crate.
pub trait ButtonVariants: Sized {
    fn with_variant(self, variant: ButtonVariant) -> Self;

    fn accent(self) -> Self {
        self.with_variant(ButtonVariant::Accent)
    }

    fn subtle(self) -> Self {
        self.with_variant(ButtonVariant::Subtle)
    }

    /// WinUI's HyperlinkButton look.
    fn hyperlink(self) -> Self {
        self.with_variant(ButtonVariant::Hyperlink)
    }

    /// gpui-component's name for [`ButtonVariants::accent`].
    fn primary(self) -> Self {
        self.accent()
    }

    /// gpui-component's name for [`ButtonVariants::subtle`].
    fn ghost(self) -> Self {
        self.subtle()
    }
}

/// A WinUI 3 button: gpui-base's button for behaviour, WinUI's button
/// template for everything you see.
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: Option<SharedString>,
    icon: Option<SharedString>,
    drop_down: bool,
    style_name: &'static str,
    overrides: Overrides,
    disabled: bool,
    selected: bool,
    accessibility_label: Option<SharedString>,
    on_click: Option<ClickHandler>,
    flyout: Option<crate::AnyFlyout>,
    tooltip: Option<SharedString>,
    navigate_uri: Option<SharedString>,
    children: Vec<AnyElement>,
    style: StyleRefinement,
}

impl Button {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            label: None,
            icon: None,
            drop_down: false,
            style_name: ButtonVariant::default().style(),
            overrides: Overrides::default(),
            disabled: false,
            selected: false,
            accessibility_label: None,
            on_click: None,
            flyout: None,
            tooltip: None,
            navigate_uri: None,
            children: Vec::new(),
            style: StyleRefinement::default(),
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// A 16px glyph from the symbol font before the label, e.g. `"\u{E8A5}"`.
    pub fn icon(mut self, glyph: impl Into<SharedString>) -> Self {
        self.icon = Some(glyph.into());
        self
    }

    /// WinUI's DropDownButton look: a chevron after the content. Pair it
    /// with [`Button::flyout`].
    pub fn drop_down(mut self) -> Self {
        self.drop_down = true;
        self
    }

    /// A [`crate::MenuFlyout`] or [`crate::Flyout`] the button opens and
    /// closes on click (WinUI's `Button.Flyout`).
    /// `ToolTipService.ToolTip`: a [`crate::tool_tip`] shown on hover.
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    pub fn flyout(mut self, flyout: impl Into<crate::AnyFlyout>) -> Self {
        self.flyout = Some(flyout.into());
        self
    }

    /// Opens `uri` on click, like HyperlinkButton's `NavigateUri`.
    pub fn navigate_uri(mut self, uri: impl Into<SharedString>) -> Self {
        self.navigate_uri = Some(uri.into());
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

    /// Uses any button-shaped template by name, e.g. one of [`styles`].
    pub fn template(mut self, style: &'static str) -> Self {
        self.style_name = style;
        self
    }

    /// Overrides one property of the template's `ContentPresenter` (or of the
    /// control itself, with part [`CONTROL`]), in one state or all of them.
    pub fn override_part(mut self, state: Option<&str>, part: &str, prop: &str, value: Override) -> Self {
        self.overrides.set(state, part.to_string(), prop.to_string(), value);
        self
    }
}

impl ButtonVariants for Button {
    fn with_variant(mut self, variant: ButtonVariant) -> Self {
        self.style_name = variant.style();
        self
    }
}

impl Disableable for Button {
    fn disabled(self, disabled: bool) -> Self {
        Button::disabled(self, disabled)
    }
}

impl Selectable for Button {
    fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.selected
    }
}

impl Styled for Button {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for Button {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let visual = VisualState::of(&self.id, window, cx);
        let state = visual.read(cx).common(self.disabled).name();
        let dress = Dress::new(self.style_name, state, &self.overrides, &visual, window, cx);
        let flyout = self.flyout.map(|menu| (menu, crate::flyout::state(&self.id, window, cx)));
        let toggle = flyout.as_ref().map(|(_, state)| state.clone());
        let on_click = self.on_click;
        let uri = self.navigate_uri;
        let base = base::Button::new(self.id.clone())
            .disabled(self.disabled)
            .selected(self.selected)
            .when_some(self.accessibility_label.or_else(|| self.label.clone()), |b, label| b.accessibility_label(label))
            .when(on_click.is_some() || toggle.is_some() || uri.is_some(), |b| {
                b.on_click(move |e, w, cx| {
                    if let Some(state) = toggle.as_ref() {
                        crate::flyout::toggle(state, w, cx);
                    }
                    if let Some(uri) = uri.as_ref() {
                        cx.open_url(uri);
                    }
                    if let Some(on_click) = on_click.as_ref() {
                        on_click(e, w, cx);
                    }
                })
            });
        let theme = cx.winui();
        let symbol = theme.symbol_font();
        let mut children = Vec::new();
        if let Some(icon) = self.icon {
            let glyph = div().font_family(symbol.clone()).text_size(px(16.)).line_height(px(16.)).child(icon);
            children.push(glyph.into_any_element());
        }
        if let Some(label) = self.label {
            children.push(label.into_any_element());
        }
        children.extend(self.children);
        if self.drop_down {
            let secondary = if self.disabled {
                theme.color(crate::tokens::keys::TEXT_FILL_COLOR_DISABLED)
            } else {
                theme.color(crate::tokens::keys::TEXT_FILL_COLOR_SECONDARY)
            };
            let chevron = div()
                .size(px(12.))
                .flex()
                .items_center()
                .justify_center()
                .font_family(symbol)
                .text_size(px(8.))
                .line_height(px(8.))
                .text_color(secondary)
                .child("\u{e96e}");
            children.push(chevron.into_any_element());
        }
        let mut base = track_pointer(dress.apply(base, None, children), &visual);
        if let Some(text) = self.tooltip {
            base = base.tooltip(crate::tool_tip(text));
        }
        base.style().refine(&self.style);
        match flyout {
            Some((flyout, state)) => crate::flyout::host(base.into_any_element(), &self.id, flyout, state, window, cx),
            None => base.into_any_element(),
        }
    }
}

/// Everything a button-shaped template paints, resolved for one state.
pub(crate) struct Dress {
    chrome: Chrome,
    padding: [Pixels; 4],
    fg: Hsla,
    font: SharedString,
    font_size: Pixels,
    focus_ring: Vec<BoxShadow>,
}

impl Dress {
    pub(crate) fn new(
        style: &'static str,
        state: &str,
        overrides: &Overrides,
        visual: &Entity<VisualState>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let template = Template::get(style).expect("unknown button template");
        let overrides = (!overrides.is_empty()).then_some(overrides);
        let look = Look::new(template, &[state], overrides, cx);
        let bg = look.color(PRESENTER, "Background");
        // Foreground is inherited: HyperlinkButton's presenter doesn't bind it
        let fg = if look.value(PRESENTER, "Foreground").is_some() {
            look.color(PRESENTER, "Foreground")
        } else {
            look.color(CONTROL, "Foreground")
        };
        let stroke = look.stroke(PRESENTER, "BorderBrush");
        let padding = look.edges(PRESENTER, "Padding");
        let widths = look.edges(PRESENTER, "BorderThickness");
        let radius = look.px(PRESENTER, "CornerRadius");
        let inner_fill = look.text(PRESENTER, "BackgroundSizing").as_deref() == Some("InnerBorderEdge");
        let font_size = look.px(CONTROL, "FontSize");
        let theme = &look.theme;
        let font = theme.font_family.clone();
        let bg_ms = motion_ms(template.transition(PRESENTER, "Background").unwrap_or(0), cx);

        let now = Instant::now();
        let (bg, animating) = visual.update(cx, |v, _| {
            let bg = v.color("background", bg, bg_ms, now);
            (bg, v.animating(now))
        });
        if animating {
            window.request_animation_frame();
        }

        Self {
            chrome: Chrome { fill: bg, stroke, widths, radius, inner_fill },
            padding,
            fg,
            font,
            font_size,
            focus_ring: focus_ring(cx),
        }
    }

    pub(crate) fn apply<E: Styled + ParentElement + InteractiveElement + IntoElement>(
        self,
        element: E,
        label: Option<SharedString>,
        children: Vec<AnyElement>,
    ) -> E {
        let [pad_l, pad_t, pad_r, pad_b] = self.padding;
        let [border_l, border_t, border_r, border_b] = self.chrome.widths;
        let focus_ring = self.focus_ring;
        element
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .pl(pad_l + border_l)
            .pt(pad_t + border_t)
            .pr(pad_r + border_r)
            .pb(pad_b + border_b)
            .rounded(self.chrome.radius)
            .text_color(self.fg)
            .font_family(self.font)
            .text_size(self.font_size)
            // Segoe UI's line box at 14px is 19px, which gives WinUI's 32px button
            .line_height(px(19.))
            .focus_visible(|s| s.shadow(focus_ring))
            .children(self.chrome.layers())
            .when_some(label, |b, label| b.child(div().relative().child(label)))
            // min_w_0 so wrapping content shrinks to a MaxWidth instead of overflowing
            .children(children.into_iter().map(|c| div().relative().min_w_0().child(c)))
    }
}

/// WinUI's focus rect, 3px outside the control (FocusVisualMargin -3): a 1px
/// inner stroke against the control, then a 2px outer one.
pub(crate) fn focus_ring(cx: &App) -> Vec<BoxShadow> {
    let ring = |spread: f32, color| BoxShadow {
        color,
        offset: point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(spread),
        inset: false,
    };
    let theme = cx.winui();
    vec![
        ring(3., theme.color(crate::tokens::keys::FOCUS_STROKE_COLOR_OUTER)),
        ring(1., theme.color(crate::tokens::keys::FOCUS_STROKE_COLOR_INNER)),
        // gpui paints shadows under the box too, where a see-through fill would show them
        ring(0., theme.color(crate::tokens::keys::SOLID_BACKGROUND_FILL_COLOR_BASE)),
    ]
}

type ToggleHandler = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

/// A WinUI 3 toggle button: a button that stays pressed. gpui-base's toggle
/// for behaviour and accessibility, `DefaultToggleButtonStyle` for the look.
#[derive(IntoElement)]
pub struct ToggleButton {
    id: ElementId,
    label: Option<SharedString>,
    checked: bool,
    disabled: bool,
    style_name: &'static str,
    overrides: Overrides,
    on_click: Option<ToggleHandler>,
    children: Vec<AnyElement>,
    style: StyleRefinement,
}

impl ToggleButton {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            label: None,
            checked: false,
            disabled: false,
            style_name: styles::DEFAULT_TOGGLE_BUTTON_STYLE,
            overrides: Overrides::default(),
            on_click: None,
            children: Vec::new(),
            style: StyleRefinement::default(),
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Called with the new checked value when the user toggles the button.
    pub fn on_click(mut self, handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    pub fn template(mut self, style: &'static str) -> Self {
        self.style_name = style;
        self
    }

    /// Overrides one property of the template's `ContentPresenter` (or of the
    /// control itself, with part [`CONTROL`]). States are WinUI's: `Checked`,
    /// `CheckedPointerOver`, `PointerOver`, ...
    pub fn override_part(mut self, state: Option<&str>, part: &str, prop: &str, value: Override) -> Self {
        self.overrides.set(state, part.to_string(), prop.to_string(), value);
        self
    }
}

impl Disableable for ToggleButton {
    fn disabled(self, disabled: bool) -> Self {
        ToggleButton::disabled(self, disabled)
    }
}

impl Selectable for ToggleButton {
    fn selected(self, selected: bool) -> Self {
        self.checked(selected)
    }

    fn is_selected(&self) -> bool {
        self.checked
    }
}

impl Styled for ToggleButton {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for ToggleButton {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for ToggleButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let visual = VisualState::of(&self.id, window, cx);
        let common = visual.read(cx).common(self.disabled);
        let state = match (self.checked, common) {
            (false, common) => common.name().to_string(),
            (true, CommonState::Normal) => "Checked".to_string(),
            (true, common) => format!("Checked{}", common.name()),
        };
        let dress = Dress::new(self.style_name, &state, &self.overrides, &visual, window, cx);
        let on_click = self.on_click;
        let toggle = base::Toggle::new(self.id.clone())
            .pressed(self.checked)
            .disabled(self.disabled)
            .when_some(self.label.clone(), |t, label| t.accessibility_label(label))
            .when_some(on_click, |t, on_click| t.on_change(move |next, _, w, cx| on_click(&next, w, cx)));
        let mut toggle = track_pointer(dress.apply(toggle, self.label, self.children), &visual);
        toggle.style().refine(&self.style);
        toggle
    }
}

type RepeatHandler = Rc<dyn Fn(&mut Window, &mut App)>;

const REPEAT_DELAY: Duration = Duration::from_millis(500);
const REPEAT_INTERVAL: Duration = Duration::from_millis(33);

#[derive(Default)]
struct RepeatState {
    // bumped on every press and release, so a stale repeat loop stops
    press: u64,
}

/// A WinUI 3 repeat button: clicks once on press, then again every interval
/// while it stays pressed. `DefaultRepeatButtonStyle` for the look.
#[derive(IntoElement)]
pub struct RepeatButton {
    id: ElementId,
    label: Option<SharedString>,
    disabled: bool,
    delay: Duration,
    interval: Duration,
    overrides: Overrides,
    on_click: Option<RepeatHandler>,
    children: Vec<AnyElement>,
    style: StyleRefinement,
}

impl RepeatButton {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            label: None,
            disabled: false,
            delay: REPEAT_DELAY,
            interval: REPEAT_INTERVAL,
            overrides: Overrides::default(),
            on_click: None,
            children: Vec::new(),
            style: StyleRefinement::default(),
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The wait before the first repeat.
    pub fn delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    /// The wait between repeats.
    pub fn interval(mut self, interval: Duration) -> Self {
        self.interval = interval;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    pub fn override_part(mut self, state: Option<&str>, part: &str, prop: &str, value: Override) -> Self {
        self.overrides.set(state, part.to_string(), prop.to_string(), value);
        self
    }
}

impl Disableable for RepeatButton {
    fn disabled(self, disabled: bool) -> Self {
        RepeatButton::disabled(self, disabled)
    }
}

impl Styled for RepeatButton {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for RepeatButton {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for RepeatButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let visual = VisualState::of(&self.id, window, cx);
        let state = visual.read(cx).common(self.disabled).name();
        let dress = Dress::new(styles::DEFAULT_REPEAT_BUTTON_STYLE, state, &self.overrides, &visual, window, cx);
        let key = ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "winui-repeat".into());
        let repeat = window.use_keyed_state(key, cx, |_, _| RepeatState::default());
        let on_click = self.on_click;
        let keyboard = on_click.clone();
        let (delay, interval) = (self.delay, self.interval);
        let base = base::Button::new(self.id.clone())
            .disabled(self.disabled)
            .when_some(self.label.clone(), |b, label| b.accessibility_label(label))
            .when_some(keyboard, |b, on_click| {
                b.on_click(move |e, w, cx| {
                    if e.is_keyboard() {
                        on_click(w, cx);
                    }
                })
            });
        let mut base = track_pointer(dress.apply(base, self.label, self.children), &visual);
        if let (Some(on_click), false) = (on_click, self.disabled) {
            let release = repeat.clone();
            let pressed = visual.clone();
            base = base
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    on_click(window, cx);
                    let press = repeat.update(cx, |r, _| {
                        r.press += 1;
                        r.press
                    });
                    // weak, so a button that stops being rendered mid-press (and
                    // never sees its mouse up) ends the repeat with its state
                    let (repeat, pressed, on_click) = (repeat.downgrade(), pressed.downgrade(), on_click.clone());
                    window
                        .spawn(cx, async move |cx| {
                            cx.background_executor().timer(delay).await;
                            loop {
                                let go = cx.update(|window, cx| {
                                    let (Some(repeat), Some(pressed)) = (repeat.upgrade(), pressed.upgrade()) else {
                                        return false;
                                    };
                                    if repeat.read(cx).press != press {
                                        return false;
                                    }
                                    // like WinUI, a press dragged off the button pauses
                                    if pressed.read(cx).is_pressed() {
                                        on_click(window, cx);
                                    }
                                    true
                                });
                                if !go.unwrap_or(false) {
                                    break;
                                }
                                cx.background_executor().timer(interval).await;
                            }
                        })
                        .detach();
                })
                .on_mouse_up(MouseButton::Left, {
                    let release = release.clone();
                    move |_, _, cx| release.update(cx, |r, _| r.press += 1)
                })
                .on_mouse_up_out(MouseButton::Left, move |_, _, cx| release.update(cx, |r, _| r.press += 1));
        }
        base.style().refine(&self.style);
        base
    }
}
