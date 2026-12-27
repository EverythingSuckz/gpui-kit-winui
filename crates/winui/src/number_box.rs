use gpui_kit::base::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, BoxShadow, Context, DispatchPhase, ElementId, Entity, EventEmitter, Focusable as _, HitboxBehavior, Hsla,
    InteractiveElement as _, IntoElement, ParentElement, Refineable as _, RenderOnce, ScrollEvent, SharedString,
    StyleRefinement, Styled, Subscription, Window, anchored, canvas, deferred, point, px,
};

use crate::ActiveWinUiTheme as _;
use crate::button::RepeatButton;
use crate::templates::Override;
use crate::text_box::TextBox;
use crate::tokens::keys;
use crate::zoom::div;

const POPUP_INDICATOR: &str = "\u{ec8f}";
const POPUP_H_OFFSET: f32 = -21.;
const POPUP_V_OFFSET: f32 = -27.;
const POPUP_PADDING: f32 = 6.;
const SPIN: f32 = 36.;
const MIN_WIDTH: f32 = 120.;
const BOX_HEIGHT: f32 = 32.;
// NumberBoxSpinButtonStyle MinWidth, the inline buttons' margins 4 / 0,4,4,4
const INLINE_W: f32 = 32.;
const INLINE_MARGIN: f32 = 4.;

/// The value changed, by typing, stepping or the wheel.
pub struct NumberBoxChanged(pub f64);

/// A NumberBox's value, range and steps, with the text field it edits.
pub struct NumberBoxState {
    value: f64,
    min: f64,
    max: f64,
    small_change: f64,
    large_change: f64,
    accepts_expression: bool,
    rounding: Option<(f64, usize)>,
    input: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<NumberBoxChanged> for NumberBoxState {}

impl NumberBoxState {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| crate::TextBox::state(window, cx));
        let subscription = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.validate(window, cx);
            }
        });
        Self {
            value: 0.,
            min: f64::MIN,
            max: f64::MAX,
            small_change: 1.,
            large_change: 10.,
            accepts_expression: false,
            rounding: None,
            input,
            _subscriptions: vec![subscription],
        }
    }

    pub fn range(mut self, min: f64, max: f64) -> Self {
        self.min = min;
        self.max = max;
        self
    }

    pub fn small_change(mut self, step: f64) -> Self {
        self.small_change = step;
        self
    }

    pub fn large_change(mut self, step: f64) -> Self {
        self.large_change = step;
        self
    }

    /// `PlaceholderText`, shown while the value is NaN.
    pub fn placeholder(self, text: impl Into<SharedString>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let text = text.into();
        self.input.update(cx, |s, cx| s.set_placeholder(text, window, cx));
        self
    }

    /// `AcceptsExpression`: `+ - * / ^` and parentheses are evaluated on commit.
    pub fn accepts_expression(mut self, accepts: bool) -> Self {
        self.accepts_expression = accepts;
        self
    }

    /// A `DecimalFormatter` with an `IncrementNumberRounder` (RoundHalfUp):
    /// values round to `increment` and show `fraction_digits` decimals.
    pub fn rounding(mut self, increment: f64, fraction_digits: usize) -> Self {
        self.rounding = Some((increment, fraction_digits));
        self
    }

    /// Sets the starting value without an event. NaN leaves the box empty.
    pub fn with_value(mut self, value: f64, window: &mut Window, cx: &mut Context<Self>) -> Self {
        self.value = self.coerce(value);
        let text = self.format(self.value);
        self.input.update(cx, |s, cx| s.set_value(text, window, cx));
        self
    }

    pub fn value(&self) -> f64 {
        self.value
    }

    pub fn set_value(&mut self, value: f64, window: &mut Window, cx: &mut Context<Self>) {
        let value = self.coerce(value);
        let text = self.format(value);
        self.input.update(cx, |s, cx| s.set_value(text, window, cx));
        if value != self.value && !(value.is_nan() && self.value.is_nan()) {
            self.value = value;
            cx.emit(NumberBoxChanged(value));
        }
        cx.notify();
    }

    fn step(&mut self, by: f64, window: &mut Window, cx: &mut Context<Self>) {
        self.validate(window, cx);
        // stepping from NaN starts at zero, as NumberBox::StepValue does
        let from = if self.value.is_nan() { 0. } else { self.value };
        self.set_value(from + by, window, cx);
    }

    fn coerce(&self, value: f64) -> f64 {
        if value.is_nan() {
            return value;
        }
        let value = match self.rounding {
            Some((inc, _)) if inc > 0. => (value / inc + 0.5).floor() * inc,
            _ => value,
        };
        value.clamp(self.min, self.max)
    }

    fn format(&self, value: f64) -> SharedString {
        match (value.is_nan(), self.rounding) {
            (true, _) => SharedString::default(),
            (false, Some((_, digits))) => format!("{value:.digits$}").into(),
            (false, None) => format_value(value),
        }
    }

    /// NumberBox::ValidateInput: a number is taken (clamped), anything else
    /// puts the last value back.
    fn validate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value();
        let text = text.trim();
        let parsed = if text.is_empty() {
            Some(f64::NAN)
        } else if self.accepts_expression {
            evaluate(text)
        } else {
            text.parse::<f64>().ok()
        };
        match parsed {
            Some(v) if v.is_finite() || v.is_nan() => self.set_value(v, window, cx),
            _ => {
                let text = self.format(self.value);
                self.input.update(cx, |s, cx| s.set_value(text, window, cx));
            }
        }
    }
}

/// NumberBoxParser: infix `+ - * / ^` with parentheses and unary minus;
/// None for anything else.
fn evaluate(text: &str) -> Option<f64> {
    struct P<'a> {
        s: &'a [u8],
        i: usize,
    }
    impl P<'_> {
        fn ws(&mut self) {
            while self.s.get(self.i).is_some_and(|c| c.is_ascii_whitespace()) {
                self.i += 1;
            }
        }
        fn eat(&mut self, c: u8) -> bool {
            self.ws();
            let hit = self.s.get(self.i) == Some(&c);
            if hit {
                self.i += 1;
            }
            hit
        }
        fn sum(&mut self) -> Option<f64> {
            let mut v = self.product()?;
            loop {
                if self.eat(b'+') {
                    v += self.product()?;
                } else if self.eat(b'-') {
                    v -= self.product()?;
                } else {
                    return Some(v);
                }
            }
        }
        fn product(&mut self) -> Option<f64> {
            let mut v = self.power()?;
            loop {
                if self.eat(b'*') {
                    v *= self.power()?;
                } else if self.eat(b'/') {
                    v /= self.power()?;
                } else {
                    return Some(v);
                }
            }
        }
        fn power(&mut self) -> Option<f64> {
            let base = self.unary()?;
            if self.eat(b'^') { Some(base.powf(self.power()?)) } else { Some(base) }
        }
        fn unary(&mut self) -> Option<f64> {
            if self.eat(b'-') {
                return Some(-self.unary()?);
            }
            if self.eat(b'(') {
                let v = self.sum()?;
                return self.eat(b')').then_some(v);
            }
            self.ws();
            let start = self.i;
            while self.s.get(self.i).is_some_and(|c| c.is_ascii_digit() || *c == b'.') {
                self.i += 1;
            }
            std::str::from_utf8(&self.s[start..self.i]).ok()?.parse().ok()
        }
    }
    let mut p = P { s: text.as_bytes(), i: 0 };
    let v = p.sum()?;
    p.ws();
    (p.i == p.s.len()).then_some(v)
}

fn format_value(value: f64) -> SharedString {
    // DecimalFormatter's default drops a zero fraction
    let rounded = (value * 1e6).round() / 1e6;
    format!("{rounded}").into()
}

/// A WinUI 3 NumberBox with `SpinButtonPlacementMode="Compact"`: a text box
/// with the popup indicator, and up/down buttons in a popup while focused.
/// Up/Down and the wheel step by SmallChange, PageUp/PageDown by LargeChange.
#[derive(IntoElement)]
pub struct NumberBox {
    id: ElementId,
    state: Entity<NumberBoxState>,
    header: Option<SharedString>,
    inline: bool,
    hidden: bool,
    style: StyleRefinement,
}

impl NumberBox {
    pub fn new(id: impl Into<ElementId>, state: &Entity<NumberBoxState>) -> Self {
        Self { id: id.into(), state: state.clone(), header: None, inline: false, hidden: false, style: StyleRefinement::default() }
    }

    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }

    /// `SpinButtonPlacementMode="Hidden"` (WinUI's default): no spin buttons
    /// or indicator; Up/Down and the wheel still step.
    pub fn hide_spin_buttons(mut self) -> Self {
        self.hidden = true;
        self
    }

    /// `SpinButtonPlacementMode="Inline"`: the up and down buttons sit in the
    /// box, always shown, in place of the popup.
    pub fn inline_spin_buttons(mut self) -> Self {
        self.inline = true;
        self
    }
}

impl Styled for NumberBox {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// The popup's spin buttons take TextControlButton* colours (the popup's
/// RepeatButton* resource remaps).
fn spin_look(button: RepeatButton) -> RepeatButton {
    let part = "ContentPresenter";
    let mut button = button
        .override_part(None, part, "BorderThickness", Override::Number(0.))
        .override_part(None, crate::templates::CONTROL, "Padding", Override::Number(0.));
    for (state, bg, border, fg) in [
        (None, keys::TEXT_CONTROL_BUTTON_BACKGROUND, keys::TEXT_CONTROL_BUTTON_BORDER_BRUSH, keys::TEXT_CONTROL_BUTTON_FOREGROUND),
        (
            Some("PointerOver"),
            keys::TEXT_CONTROL_BUTTON_BACKGROUND_POINTER_OVER,
            keys::TEXT_CONTROL_BUTTON_BORDER_BRUSH_POINTER_OVER,
            keys::TEXT_CONTROL_BUTTON_FOREGROUND_POINTER_OVER,
        ),
        (
            Some("Pressed"),
            keys::TEXT_CONTROL_BUTTON_BACKGROUND_PRESSED,
            keys::TEXT_CONTROL_BUTTON_BORDER_BRUSH_PRESSED,
            keys::TEXT_CONTROL_BUTTON_FOREGROUND_PRESSED,
        ),
    ] {
        button = button
            .override_part(state, part, "Background", Override::Resource(bg.into()))
            .override_part(state, part, "BorderBrush", Override::Resource(border.into()))
            .override_part(state, part, "Foreground", Override::Resource(fg.into()));
    }
    // a spin button at the range's end keeps RepeatButton's disabled look; the style maps only its border
    button
        .override_part(Some("Disabled"), part, "Background", Override::Resource(keys::REPEAT_BUTTON_BACKGROUND_DISABLED.into()))
        .override_part(Some("Disabled"), part, "BorderBrush", Override::Resource(keys::TEXT_CONTROL_BUTTON_BORDER_BRUSH.into()))
        .override_part(Some("Disabled"), part, "Foreground", Override::Resource(keys::REPEAT_BUTTON_FOREGROUND_DISABLED.into()))
}

impl RenderOnce for NumberBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = self.state.clone();
        let input = state.read(cx).input.clone();
        let focused = input.focus_handle(cx).is_focused(window);
        let (small, large) = (state.read(cx).small_change, state.read(cx).large_change);
        let t = cx.winui();
        let symbols = t.symbol_font();
        let indicator_fg = t.color(keys::TEXT_FILL_COLOR_SECONDARY_BRUSH);
        let popup_bg = t.color(keys::ACRYLIC_BACKGROUND_FILL_COLOR_DEFAULT_BRUSH);
        let popup_border = t.color(keys::SURFACE_STROKE_COLOR_FLYOUT_BRUSH);
        let overlay_radius = t.radius(keys::OVERLAY_CORNER_RADIUS);
        let shadow_a = if t.is_dark() { 0.26 } else { 0.14 };

        let indicator = div()
            .flex_none()
            .mr(px(2.))
            .font_family(symbols.clone())
            .text_size(px(12.))
            .text_color(indicator_fg)
            .child(POPUP_INDICATOR);

        // NumberBox::UpdateSpinButtonEnabled: without wrapping, up stops at Maximum and down at Minimum
        let at_limit = {
            let s = state.read(cx);
            move |by: f64| !s.value.is_nan() && if by > 0. { s.value >= s.max } else { s.value <= s.min }
        };
        let spin = |name: &'static str, glyph: &'static str, by: f64| {
            let state = state.clone();
            spin_look(RepeatButton::new(name))
                .disabled(at_limit(by))
                .w(px(SPIN))
                .h(px(SPIN))
                .child(div().font_family(symbols.clone()).text_size(px(16.)).line_height(px(16.)).child(glyph))
                .on_click(move |window, cx| state.update(cx, |s, cx| s.step(by, window, cx)))
        };
        let refocus = input.focus_handle(cx);
        let inline = self.inline;
        let inline_spin = |name: &'static str, glyph: &'static str, by: f64| {
            let state = state.clone();
            let refocus = input.focus_handle(cx);
            spin_look(RepeatButton::new(name))
                .disabled(at_limit(by))
                .w(px(INLINE_W))
                .h_full()
                .child(div().font_family(symbols.clone()).text_size(px(12.)).line_height(px(12.)).child(glyph))
                .on_click(move |window, cx| {
                    state.update(cx, |s, cx| s.step(by, window, cx));
                    window.focus(&refocus, cx);
                })
        };
        let inline_buttons = inline.then(|| {
            // the buttons sit over the text box, whose I-beam would otherwise show through
            div()
                .id("winui-number-box-inline-spin")
                .cursor_default()
                .absolute()
                .bottom_0()
                .right_0()
                .h(px(BOX_HEIGHT))
                .flex()
                .gap(px(INLINE_MARGIN))
                .p(px(INLINE_MARGIN))
                .child(inline_spin("winui-number-box-inline-up", "\u{e70e}", small))
                .child(inline_spin("winui-number-box-inline-down", "\u{e70d}", -small))
        });
        let hidden = self.hidden && !inline;
        let popup = (focused && !inline && !hidden).then(|| {
            let popup_w = 2. * POPUP_PADDING + SPIN + 2.;
            div()
                .absolute()
                .bottom(px(BOX_HEIGHT - POPUP_V_OFFSET))
                .right(px(-(popup_w + POPUP_H_OFFSET)))
                .child(deferred(
                    anchored().child(
                        div()
                            .id("winui-number-box-popup")
                            .occlude()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .p(px(POPUP_PADDING))
                            .rounded(overlay_radius)
                            .bg(popup_bg)
                            .border_1()
                            .border_color(popup_border)
                            .shadow(vec![BoxShadow {
                                color: Hsla { h: 0., s: 0., l: 0., a: shadow_a },
                                offset: point(px(0.), px(8.)),
                                blur_radius: px(16.),
                                spread_radius: px(0.),
                                inset: false,
                            }])
                            // the buttons are not tab stops: focus goes back to the text
                            // once the button has taken it on mouse down
                            .capture_any_mouse_down(move |_, window, cx| {
                                let focus = refocus.clone();
                                window.defer(cx, move |window, cx| window.focus(&focus, cx));
                            })
                            .child(spin("winui-number-box-up", "\u{e70e}", small))
                            .child(spin("winui-number-box-down", "\u{e70d}", -small)),
                    ),
                ))
        });

        // NumberBox::OnNumberBoxScroll: a focused box steps with the wheel
        let wheel = {
            let state = state.clone();
            let input = input.clone();
            canvas(
                |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                move |_, hitbox, window, _| {
                    window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                        if phase != DispatchPhase::Capture || !hitbox.is_hovered(window) {
                            return;
                        }
                        if !input.focus_handle(cx).is_focused(window) {
                            return;
                        }
                        cx.stop_propagation();
                        let dy = event.delta.pixel_delta(px(1.)).y.as_f32();
                        if event.delta.precise() || dy == 0. {
                            return;
                        }
                        let by = if dy > 0. { small } else { -small };
                        state.update(cx, |s, cx| s.step(by, window, cx));
                    });
                },
            )
            .absolute()
            .inset_0()
        };

        let keys_state = state.clone();
        let hidden = self.hidden;
        let mut root = div()
            .id(self.id)
            .relative()
            // only the inline buttons ask for NumberBox's own MinWidth
            .min_w(px(if inline { MIN_WIDTH } else { 64. }))
            .child(
                TextBox::new(&input)
                    .when_some(self.header, |b, header| b.header(header))
                    .map(|b| match (inline, hidden) {
                        (true, _) => b.trailing(div().flex_none().w(px(2. * (INLINE_W + INLINE_MARGIN) - 7.))),
                        (false, true) => b,
                        (false, false) => b.trailing(indicator),
                    }),
            )
            .child(wheel)
            .children(inline_buttons)
            .children(popup)
            .capture_key_down(move |event, window, cx| {
                let by = match event.keystroke.key.as_str() {
                    "up" => small,
                    "down" => -small,
                    "pageup" => large,
                    "pagedown" => -large,
                    _ => return,
                };
                cx.stop_propagation();
                keys_state.update(cx, |s, cx| s.step(by, window, cx));
            });
        root.style().refine(&self.style);
        root
    }
}

#[cfg(test)]
mod tests {
    use super::evaluate;

    #[test]
    fn evaluates_expressions() {
        assert_eq!(evaluate("1 + 2^2"), Some(5.));
        assert_eq!(evaluate("-(3 - 5) * 2 ^ 3 ^ 0"), Some(4.));
        assert_eq!(evaluate("2 +"), None);
        assert_eq!(evaluate("abc"), None);
    }
}
