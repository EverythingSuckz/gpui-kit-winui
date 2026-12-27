//! WinUI Gallery's Easing Functions page.
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Context, Entity, SharedString, Window, px, rgb};
use gpui_kit_winui::tokens::AccentShade;
use gpui_kit_winui::visual::motion_ms;
use gpui_kit_winui::{
    ActiveWinUiTheme as _, Button, ComboBox, Easing, EasingFunction, EasingMode, NumberBox, NumberBoxChanged, NumberBoxState, RadioButton,
};
use web_time::Instant;

use crate::{Gallery, body, sample};
use gpui_kit_winui::zoom::div;

const MODES: [(&str, EasingMode); 3] =
    [("EaseOut", EasingMode::EaseOut), ("EaseIn", EasingMode::EaseIn), ("EaseInOut", EasingMode::EaseInOut)];

/// A square's TranslateTransform.X and the animation running on it.
#[derive(Clone, Copy)]
struct Slide {
    from: f32,
    to: f32,
    // start, duration in milliseconds and curve
    run: Option<(Instant, u32, Easing)>,
}

impl Slide {
    const REST: Self = Self { from: 0., to: 0., run: None };

    fn x(&self, now: Instant) -> f32 {
        let Some((start, duration, easing)) = self.run else { return self.to };
        let t = now.saturating_duration_since(start).as_secs_f32() * 1000. / duration as f32;
        if t >= 1. {
            return self.to;
        }
        let x = self.from + (self.to - self.from) * easing.ease(t);
        // a huge exponent overflows
        if x.is_finite() { x } else { self.to }
    }

    fn running(&self, now: Instant) -> bool {
        self.run.is_some_and(|(start, duration, _)| now.saturating_duration_since(start).as_millis() < u128::from(duration))
    }

    // the page's click handlers: from where the square is, to the other side
    fn start(&mut self, duration: u32, easing: Easing, cx: &App) {
        let now = Instant::now();
        let from = self.x(now);
        let to = if from > 0. { 0. } else { 200. };
        let duration = motion_ms(duration, cx);
        *self = Self { from, to, run: (duration > 0).then_some((now, duration, easing)) };
    }
}

/// State the page's samples keep between frames.
pub(crate) struct State {
    slides: [Slide; 4],
    accelerate: Entity<NumberBoxState>,
    decelerate: Entity<NumberBoxState>,
    function: usize,
    mode: usize,
}

impl State {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        let mut exponent = |value: f64| {
            let state = cx.new(|cx| NumberBoxState::new(window, cx).with_value(value, window, cx));
            cx.subscribe(&state, |_, _, _: &NumberBoxChanged, cx| cx.notify()).detach();
            state
        };
        Self { accelerate: exponent(4.5), decelerate: exponent(7.), slides: [Slide::REST; 4], function: 0, mode: 0 }
    }
}

impl Gallery {
    pub(crate) fn easing_function_samples(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let state = &self.easing_function;
        let now = Instant::now();
        if state.slides.iter().any(|s| s.running(now)) {
            window.request_animation_frame();
        }
        let xs = state.slides.map(|s| s.x(now));
        let (function, mode) = (state.function, state.mode);
        let accelerate = state.accelerate.read(cx).value();
        let decelerate = state.decelerate.read(cx).value();
        let accent = rgb(cx.winui().accent.shade(AccentShade::Base));

        // an empty box leaves ExponentialEase's own exponent
        let exponential = |value: f64| EasingFunction::Exponential { exponent: if value.is_finite() { value as f32 } else { 2. } };
        // the button and the Rectangle, centred in the Grid's 300 wide column
        let demo = |index: usize, name: &'static str, duration: u32, easing: Easing| {
            let this = this.clone();
            let button = Button::new(SharedString::from(format!("easing-animate-{index}")))
                .label("Animate")
                .accessibility_label(name)
                .on_click(move |_, _, cx| {
                    this.update(cx, |g, cx| {
                        g.easing_function.slides[index].start(duration, easing, cx);
                        cx.notify();
                    })
                    .ok();
                });
            let square = div().flex_none().size(px(50.)).relative().left(px(xs[index])).bg(accent);
            div().flex().items_center().child(button).child(div().w(px(300.)).flex().justify_center().child(square))
        };

        // the RichTextBlock above the samples
        let guidance = div()
            .max_w(px(1064.))
            .mr(px(24.))
            .child(body("- Use the Standard easing function for animating general property changes."))
            .child(body("- Use the Accelerate easing function to animate objects that are exiting the scene."))
            .child(body("- Use the Decelerate easing function to animate objects that are entering the scene."))
            .into_any_element();

        let standard = self.example(
            "easing-standard",
            sample(include_str!("../../samples/EasingFunctionStandard.txt"), &[]),
            demo(
                0,
                "Animate rectangle using Standard Easing Function",
                500,
                Easing::new(EasingFunction::Circle).mode(EasingMode::EaseInOut),
            ),
            None,
            None,
            cx,
        );

        let exponent = |id: &'static str, state: &Entity<NumberBoxState>| {
            NumberBox::new(id, state).header("Exponent").hide_spin_buttons().w(px(64.)).into_any_element()
        };
        let accelerate_options = exponent("AccelerateEasingExponent", &self.easing_function.accelerate);
        let accelerated = self.example(
            "easing-accelerate",
            sample(include_str!("../../samples/EasingFunctionAccelerate.txt"), &[("AccelerateEasingExponent", accelerate.to_string())]),
            demo(
                1,
                "Animate rectangle using Accelerate Easing Function",
                150,
                Easing::new(exponential(accelerate)).mode(EasingMode::EaseIn),
            ),
            None,
            Some(accelerate_options),
            cx,
        );
        let decelerate_options = exponent("DecelerateEasingExponent", &self.easing_function.decelerate);
        let decelerated = self.example(
            "easing-decelerate",
            sample(include_str!("../../samples/EasingFunctionDecelerate.txt"), &[("DecelerateEasingExponent", decelerate.to_string())]),
            demo(2, "Animate rectangle using Decelerate Easing Function", 300, Easing::new(exponential(decelerate))),
            None,
            Some(decelerate_options),
            cx,
        );

        let chosen = EasingFunction::ALL[function];
        let pick = this.clone();
        let combo = ComboBox::new("EasingComboBox")
            .items(EasingFunction::ALL.map(|f| f.name().to_string()))
            .selected_index(Some(function))
            .on_change(move |index: &usize, _, cx| {
                let index = *index;
                pick.update(cx, |g, cx| {
                    g.easing_function.function = index;
                    cx.notify();
                })
                .ok();
            });
        let options = div().flex().flex_col().items_start().gap(px(8.)).child(combo).children(MODES.iter().enumerate().map(|(i, (label, _))| {
            let this = this.clone();
            RadioButton::new(SharedString::from(format!("easing-mode-{i}"))).label(*label).checked(mode == i).on_click(move |_, cx| {
                this.update(cx, |g, cx| {
                    g.easing_function.mode = i;
                    cx.notify();
                })
                .ok();
            })
        }));
        let other = self.example(
            "easing-other",
            sample(include_str!("../../samples/EasingFunctionOther.txt"), &[("EasingFunction", chosen.name().to_string())]),
            demo(3, "Animate rectangle using an Easing Function", 500, Easing::new(chosen).mode(MODES[mode].1)),
            None,
            Some(options.into_any_element()),
            cx,
        );

        vec![guidance, standard, accelerated, decelerated, other]
    }
}
