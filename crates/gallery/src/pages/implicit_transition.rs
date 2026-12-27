//! WinUI Gallery's Implicit Transitions page.
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, Context, Entity, FontWeight, Hsla, KeyDownEvent, PathBuilder, Pixels, SharedString, Window, canvas,
    linear_color_stop, linear_gradient, point, px, rgb,
};
use gpui_kit_winui::tokens::{AccentShade, ThemeVariant, keys};
use gpui_kit_winui::{
    ActiveWinUiTheme as _, BrushTransition, Button, CheckBox, NumberBox, NumberBoxState, RequestedTheme, ScalarTransition,
    Vector3Transition,
};

use crate::{Gallery, body, sample};
use gpui_kit_winui::zoom::{self, div};

/// State the page's samples keep between frames.
pub(crate) struct State {
    opacity: f32,
    rotation: f32,
    scale: f32,
    translation: f32,
    scale_axes: [bool; 3],
    translation_axes: [bool; 3],
    yellow: bool,
    dark: bool,
    option: bool,
    opacity_box: Entity<NumberBoxState>,
    rotation_box: Entity<NumberBoxState>,
    scale_box: Entity<NumberBoxState>,
    translation_box: Entity<NumberBoxState>,
}

impl State {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        let mut number = |max, value| cx.new(|cx| NumberBoxState::new(window, cx).range(0., max).with_value(value, window, cx));
        Self {
            opacity: 0.5,
            rotation: 0.,
            scale: 1.,
            translation: 0.,
            scale_axes: [true; 3],
            translation_axes: [true; 3],
            yellow: false,
            dark: false,
            option: false,
            opacity_box: number(1., 0.5),
            rotation_box: number(360., 45.),
            scale_box: number(5., 1.),
            translation_box: number(200., 1.),
        }
    }
}

type Set = fn(&mut State, f32);

/// A 50px square turned about its middle, its gradient turning with it.
fn turned_square(degrees: f32, accent: Hsla) -> impl IntoElement {
    let paint = move |_: Bounds<Pixels>, (bounds, zoom): (Bounds<Pixels>, f32), window: &mut Window, _: &mut App| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let center = bounds.center();
        let corner = |x: f32, y: f32| center + point(px((x * cos - y * sin) * zoom), px((x * sin + y * cos) * zoom));
        let mut path = PathBuilder::fill();
        path.move_to(corner(-25., -25.));
        path.line_to(corner(25., -25.));
        path.line_to(corner(25., 25.));
        path.line_to(corner(-25., 25.));
        path.close();
        // gpui measures a gradient over the path's bounding box, which grows as it turns
        let share = 25. / (50. * (sin.abs() + cos.abs()));
        let light: Hsla = rgb(0xd3d3d3).into();
        if let Ok(path) = path.build() {
            window.paint_path(
                path,
                linear_gradient(180. + degrees, linear_color_stop(light, 0.5 - share), linear_color_stop(accent, 0.5 + share)),
            );
        }
    };
    canvas(|bounds, _, _| zoom::place(bounds), paint).size(px(50.))
}

impl Gallery {
    pub(crate) fn implicit_transition_samples(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let accent: Hsla = rgb(cx.winui().accent.shade(AccentShade::Base)).into();
        let state = &self.implicit_transition;
        let narrow = self.narrow;

        let set = |change: Set, value: f32| {
            let this = this.clone();
            move |cx: &mut App| {
                this.update(cx, |g, cx| {
                    change(&mut g.implicit_transition, value);
                    cx.notify();
                })
                .ok();
            }
        };
        // a NumberBox and the button that applies it, as Enter in the box does
        let custom = |id: &'static str, number: &Entity<NumberBoxState>, header: &'static str, label: &'static str, change: Set| {
            let this = this.clone();
            let state = number.clone();
            let apply = move |cx: &mut App| {
                let value = state.read(cx).value();
                let value = if value.is_nan() { 0. } else { value as f32 };
                this.update(cx, |g, cx| {
                    change(&mut g.implicit_transition, value);
                    cx.notify();
                })
                .ok();
            };
            let enter = apply.clone();
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .m(px(5.))
                        .on_key_down(move |event: &KeyDownEvent, window, cx| {
                            if event.keystroke.key == "enter" {
                                let enter = enter.clone();
                                // the box takes the text in after this
                                window.defer(cx, move |_, cx| enter(cx));
                            }
                        })
                        .child(NumberBox::new(id, number).header(header).hide_spin_buttons().w_full()),
                )
                .child(Button::new(SharedString::from(format!("{id}-set"))).label(label).m(px(5.)).on_click(move |_, _, cx| apply(cx)))
        };
        let presets = |id: &'static str, change: Set, values: [(&'static str, f32); 3]| {
            values.into_iter().enumerate().map(move |(i, (label, value))| {
                let set = set(change, value);
                Button::new((id, i)).label(label).m(px(5.)).on_click(move |_, _, cx| set(cx))
            })
        };
        let axes = |id: &'static str, on: [bool; 3], which: fn(&mut State) -> &mut [bool; 3]| {
            let this = this.clone();
            div().flex().flex_col().items_start().child(body("Components")).children(["Animate X", "Animate Y", "Animate Z"].into_iter().enumerate().map(
                move |(i, label)| {
                    let this = this.clone();
                    CheckBox::new((id, i)).label(label).checked(on[i]).on_click(move |on: &bool, _, cx: &mut App| {
                        let on = *on;
                        this.update(cx, |g, cx| {
                            which(&mut g.implicit_transition)[i] = on;
                            cx.notify();
                        })
                        .ok();
                    })
                },
            ))
        };
        let place = || div().ml(px(45.)).mt(px(5.)).mr(px(5.)).mb(px(5.));
        // under the sample on a phone, the options no longer make room for it
        let roomy = |square: gpui_kit_winui::zoom::Div| div().w_full().flex_1().when(narrow, |d| d.min_h(px(260.))).child(place().child(square));
        let written = |axes: [bool; 3]| axes.map(|on| on.to_string()).join(", ");

        let opacity = ScalarTransition::default().animate("implicit-opacity", state.opacity, window, cx);
        let rotation = ScalarTransition::default().animate("implicit-rotation", state.rotation, window, cx);
        let transition = Vector3Transition { components: state.scale_axes, ..Default::default() };
        let scale = transition.animate("implicit-scale", [state.scale; 3], window, cx);
        let transition = Vector3Transition { components: state.translation_axes, ..Default::default() };
        let translation = transition.animate("implicit-translation", [state.translation; 3], window, cx);
        let background = rgb(if state.yellow { 0xffff00 } else { 0x0000ff });
        let background = BrushTransition::default().animate("implicit-background", background, window, cx);

        let opacity_sample = self.example(
            "implicit-opacity",
            sample(
                include_str!("../../samples/ImplicitTransitionAutomaticallyAnimateChangesOpacity.txt"),
                &[("Opacity", format!("{:?}", state.opacity))],
            ),
            place().child(div().size(px(50.)).bg(accent).opacity(opacity)),
            None,
            Some(
                custom("OpacityNumberBox", &state.opacity_box, "Opacity (0.0 to 1.0)", "Set Opacity", |s, v| s.opacity = v).into_any_element(),
            ),
            cx,
        );
        let rotation_sample = self.example(
            "implicit-rotation",
            sample(
                include_str!("../../samples/ImplicitTransitionAutomaticallyAnimateChangesRotation.txt"),
                &[("Rotation", format!("{:?}", state.rotation))],
            ),
            place().child(turned_square(rotation, accent)),
            None,
            Some(
                custom("RotationNumberBox", &state.rotation_box, "Rotation (0.0 to 360.0)", "Set Rotation", |s, v| s.rotation = v)
                    .into_any_element(),
            ),
            cx,
        );
        let scale_presets =
            [("Set Scale to (0.5, 0.5, 0.5)", 0.5), ("Set Scale to (1.0, 1.0, 1.0)", 1.), ("Set Scale to (2.0, 2.0, 2.0)", 2.)];
        let scale_sample = self.example(
            "implicit-scale",
            sample(
                include_str!("../../samples/ImplicitTransitionAutomaticallyAnimateChangesScale.txt"),
                &[("Scale", format!("{:?}", state.scale)), ("Components", written(state.scale_axes))],
            ),
            roomy(div().w(px(50. * scale[0])).h(px(50. * scale[1])).bg(accent)),
            None,
            Some(
                div()
                    .flex()
                    .flex_col()
                    .children(presets("scale-preset", |s, v| s.scale = v, scale_presets))
                    .child(axes("scale-axis", state.scale_axes, |s| &mut s.scale_axes))
                    .child(custom("ScaleNumberBox", &state.scale_box, "Scale (0.0 to 5.0)", "Set custom scale", |s, v| s.scale = v))
                    .into_any_element(),
            ),
            cx,
        );
        let translation_presets = [
            ("Set Translation to (0, 0, 0)", 0.),
            ("Set Translation to (100, 100, 100)", 100.),
            ("Set Translation to (200, 200, 200)", 200.),
        ];
        let translation_sample = self.example(
            "implicit-translation",
            sample(
                include_str!("../../samples/ImplicitTransitionAutomaticallyAnimateChangesTranslation.txt"),
                &[("Translation", format!("{:?}", state.translation)), ("Components", written(state.translation_axes))],
            ),
            roomy(div().relative().left(px(translation[0])).top(px(translation[1])).size(px(50.)).bg(accent)),
            None,
            Some(
                div()
                    .flex()
                    .flex_col()
                    .children(presets("translation-preset", |s, v| s.translation = v, translation_presets))
                    .child(axes("translation-axis", state.translation_axes, |s| &mut s.translation_axes))
                    .child(custom(
                        "TranslationNumberBox",
                        &state.translation_box,
                        "Translation (0.0 to 200.0)",
                        "Set custom Translation",
                        |s, v| s.translation = v,
                    ))
                    .into_any_element(),
            ),
            cx,
        );
        let toggle = |id: &'static str, label: &'static str, change: fn(&mut State)| {
            let this = this.clone();
            Button::new(id).label(label).on_click(move |_, _, cx: &mut App| {
                this.update(cx, |g, cx| {
                    change(&mut g.implicit_transition);
                    cx.notify();
                })
                .ok();
            })
        };
        let background_sample = self.example(
            "implicit-background",
            sample(include_str!("../../samples/ImplicitTransitionImplicitlyAnimateBackgroundChanges.txt"), &[]),
            place().child(div().size(px(50.)).bg(background)),
            None,
            Some(toggle("BgColorBtn", "Change Background Color", |s| s.yellow = !s.yellow).into_any_element()),
            cx,
        );

        let theme = if state.dark { ThemeVariant::Dark } else { ThemeVariant::Light };
        let option = state.option;
        let (fill, text) = {
            let _theme = theme.enter(cx);
            let t = cx.winui();
            (t.color(keys::SOLID_BACKGROUND_FILL_COLOR_BASE_BRUSH), t.color(keys::TEXT_FILL_COLOR_PRIMARY_BRUSH))
        };
        let fill = BrushTransition::default().animate("implicit-theme", fill, window, cx);
        let content = div()
            .w(px(300.))
            .max_w_full()
            .min_h(px(200.))
            .bg(fill)
            .border_1()
            .border_color(rgb(0x696969))
            .p(px(12.))
            .flex()
            .flex_col()
            .items_start()
            .gap(px(6.))
            .text_color(text)
            .child(div().text_size(px(20.)).line_height(px(28.)).font_weight(FontWeight::SEMIBOLD).child("Lorem Ipsum"))
            .child(body("The background of this grid animates when the theme changes."))
            .child(Button::new("implicit-action").label("Action"))
            .child(CheckBox::new("implicit-option").label("Option").checked(option).on_click({
                let this = this.clone();
                move |on: &bool, _, cx: &mut App| {
                    let on = *on;
                    this.update(cx, |g, cx| {
                        g.implicit_transition.option = on;
                        cx.notify();
                    })
                    .ok();
                }
            }));
        let theme_sample = self.example(
            "implicit-theme",
            sample(include_str!("../../samples/ImplicitTransitionImplicitlyAnimateGridTheme.txt"), &[]),
            RequestedTheme::new(theme, content),
            None,
            Some(toggle("ChangeThemeBtn", "Change Theme", |s| s.dark = !s.dark).into_any_element()),
            cx,
        );
        vec![opacity_sample, rotation_sample, scale_sample, translation_sample, background_sample, theme_sample]
    }
}
