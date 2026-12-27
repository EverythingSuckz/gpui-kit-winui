//! WinUI Gallery's ScrollView page.
use std::sync::Arc;
use std::time::Duration;

use web_time::Instant;

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Entity, Image, ImageFormat, SharedString, WeakEntity, Window, px};
use gpui_kit_winui::{
    Button, ComboBox, NumberBox, NumberBoxChanged, NumberBoxState, ScrollBarVisibility, ScrollKeyFrame, ScrollView, ScrollViewState,
    ScrollingAnimation, ScrollingContentOrientation, ScrollingEasing, ScrollingScrollMode, ScrollingZoomMode, SmoothImage,
};

use crate::{Gallery, body, landscape, sample, scenery};
use gpui_kit_winui::zoom::{Div, div};

const SCROLL_MODES: [(&str, ScrollingScrollMode); 3] =
    [("Enabled", ScrollingScrollMode::Enabled), ("Disabled", ScrollingScrollMode::Disabled), ("Auto", ScrollingScrollMode::Auto)];
const VISIBILITY: [(&str, ScrollBarVisibility); 3] =
    [("Auto", ScrollBarVisibility::Auto), ("Visible", ScrollBarVisibility::Visible), ("Hidden", ScrollBarVisibility::Hidden)];
const ANIMATIONS: [&str; 3] = ["Default", "Accordion", "Teleportation"];

/// State the page's samples keep between frames.
pub(crate) struct State {
    content: Entity<ScrollViewState>,
    velocity_view: Entity<ScrollViewState>,
    animated: Entity<ScrollViewState>,
    zoom: Entity<NumberBoxState>,
    velocity: Entity<NumberBoxState>,
    duration: Entity<NumberBoxState>,
    zoom_disabled: bool,
    scroll_modes: [usize; 2],
    visibility: [usize; 2],
    last_velocity: f64,
    animation: usize,
    /// When the page was last opened.
    entered: Option<Instant>,
}

impl State {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        let mut number = |value: f64, (min, max): (f64, f64), small: f64, large: f64, digits: usize| {
            cx.new(|cx| {
                let state = NumberBoxState::new(window, cx).range(min, max).small_change(small).large_change(large);
                let state = if digits > 0 { state.rounding(0.1, digits) } else { state };
                state.with_value(value, window, cx)
            })
        };
        let zoom = number(4., (0.1, 10.), 1., 10., 1);
        let velocity = number(30., (-200., 200.), 10., 30., 0);
        let duration = number(1500., (1000., 5000.), 500., 1000., 0);
        let content = cx.new(|_| ScrollViewState::new());
        cx.subscribe(&zoom, |g, _, e: &NumberBoxChanged, cx| {
            let factor = e.0 as f32;
            if factor.is_finite() {
                g.scroll_view.content.update(cx, |view, cx| view.zoom_to(factor, None, ScrollingAnimation::Default, cx));
            }
            cx.notify();
        })
        .detach();
        cx.subscribe_in(&velocity, window, |g, _, e: &NumberBoxChanged, window, cx| g.scroll_view.set_velocity(e.0, window, cx))
            .detach();
        cx.subscribe(&duration, |_, _, _: &NumberBoxChanged, cx| cx.notify()).detach();
        Self {
            content,
            velocity_view: cx.new(|_| ScrollViewState::new()),
            animated: cx.new(|_| ScrollViewState::new()),
            zoom,
            velocity,
            duration,
            zoom_disabled: false,
            scroll_modes: [2, 2],
            visibility: [0, 0],
            last_velocity: 30.,
            animation: 0,
            entered: None,
        }
    }

    /// The page's ZoomTo on load: from 1, about the middle of the 400x266 view.
    fn zoom_in(&self, cx: &mut Context<Gallery>) {
        let factor = self.zoom.read(cx).value() as f32;
        if factor.is_finite() {
            self.content.update(cx, |view, cx| {
                view.zoom_to(1., None, ScrollingAnimation::Disabled, cx);
                view.zoom_to(factor, Some((200., 133.)), ScrollingAnimation::Default, cx);
            });
        }
    }

    /// `NbVerticalVelocity_ValueChanged`.
    fn set_velocity(&mut self, new: f64, window: &mut Window, cx: &mut Context<Gallery>) {
        if !new.is_finite() || new == self.last_velocity {
            return;
        }
        let view = self.velocity_view.read(cx);
        let (offset, max) = (view.offset().1, view.scrollable().1);
        let velocity = velocity_for(new, self.last_velocity, offset <= 0., offset >= max);
        self.last_velocity = velocity;
        self.velocity_view.update(cx, |view, cx| {
            view.stop();
            view.add_scroll_velocity(0., velocity as f32, Some(0.), cx);
        });
        if velocity != new {
            let state = self.velocity.clone();
            window.defer(cx, move |window, cx| state.update(cx, |state, cx| state.set_value(velocity, window, cx)));
        }
        cx.notify();
    }
}

/// Speeds up to 30 don't move, so the sample skips over them and turns round at
/// either end.
fn velocity_for(new: f64, old: f64, at_top: bool, at_bottom: bool) -> f64 {
    if (-30. ..=30.).contains(&new) {
        if new < old {
            if at_top { 30. } else { -30. }
        } else if at_bottom {
            -30.
        } else {
            30.
        }
    } else if new < 30. && at_top {
        30.
    } else if new > 30. && at_bottom {
        -30.
    } else {
        new
    }
}

/// The sample's `ScrollAnimationStarting`, from `current` to `target`.
fn animation_frames(kind: usize, x: f32, current: f32, target: f32) -> Vec<ScrollKeyFrame> {
    let frame = |progress: f32, y: f32, easing: ScrollingEasing| ScrollKeyFrame { progress, offset: (x, y), easing };
    let delta = target - current;
    match kind {
        1 => {
            let mut swing = 0.1 * delta;
            let mut frames = Vec::new();
            for step in 0..3 {
                frames.push(frame(1. - 0.4 / 2f32.powi(step), target + swing, ScrollingEasing::Default));
                swing /= -2.;
            }
            frames.push(frame(1., target, ScrollingEasing::Default));
            frames
        }
        2 => vec![
            frame(0.499_999, target - 0.9 * delta, ScrollingEasing::Bezier([1., 0., 1., 0.])),
            frame(0.5, target - 0.1 * delta, ScrollingEasing::Step),
            frame(1., target, ScrollingEasing::Bezier([0., 1., 0., 1.])),
        ],
        _ => vec![frame(1., target, ScrollingEasing::Default)],
    }
}

fn set(this: &WeakEntity<Gallery>, cx: &mut gpui_kit::App, f: impl FnOnce(&mut State)) {
    this.update(cx, |g, cx| {
        f(&mut g.scroll_view);
        cx.notify();
    })
    .ok();
}

fn treetops() -> Arc<Image> {
    static IMAGE: std::sync::OnceLock<Arc<Image>> = std::sync::OnceLock::new();
    let bytes = include_bytes!("../../assets/treetops.jpg");
    IMAGE.get_or_init(|| Arc::new(Image::from_bytes(ImageFormat::Jpeg, bytes.to_vec()))).clone()
}

/// The sample's StackPanel of pictures, stretched to the view's 400 width.
fn pictures(images: impl IntoIterator<Item = (Arc<Image>, f32)>) -> Div {
    let images = images.into_iter().enumerate();
    div().flex().flex_col().children(images.map(|(i, (image, height))| SmoothImage::new(i, image, px(400.), px(height))))
}

/// The sample's text above its ScrollView, 16 apart.
fn described(text: &'static str, view: impl IntoElement) -> Div {
    div().w_full().flex_1().flex().flex_col().items_start().gap(px(16.)).child(body(text)).child(view)
}

/// One row of an options grid: the label column, 12, then the control.
fn row(label: &'static str, label_width: f32, control: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .child(body(label).flex_none().w(px(label_width)).whitespace_nowrap())
        .child(div().flex_1().min_w_0().flex().flex_col().child(control))
}

fn options(min_width: f32) -> Div {
    div().min_w(px(min_width)).flex().flex_col().gap(px(16.))
}

impl Gallery {
    pub(crate) fn scroll_view_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.scroll_view.entered != Some(self.entered) {
            self.scroll_view.entered = Some(self.entered);
            self.scroll_view.zoom_in(cx);
        }
        vec![self.scroll_view_content(cx), self.scroll_view_velocity(cx), self.scroll_view_animation(cx)]
    }

    fn scroll_view_content(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let state = &self.scroll_view;
        let (modes, visibility, zoom_disabled) = (state.scroll_modes, state.visibility, state.zoom_disabled);
        let zoom_mode = if zoom_disabled { ScrollingZoomMode::Disabled } else { ScrollingZoomMode::Enabled };
        let view = ScrollView::new("scrollView1")
            .state(&state.content)
            .content_orientation(ScrollingContentOrientation::None)
            .zoom_mode(zoom_mode)
            .tab_stop(true)
            .horizontal_scroll_mode(SCROLL_MODES[modes[0]].1)
            .vertical_scroll_mode(SCROLL_MODES[modes[1]].1)
            .horizontal_bar(VISIBILITY[visibility[0]].1)
            .vertical_bar(VISIBILITY[visibility[1]].1)
            .w(px(400.))
            .h(px(266.))
            .zoom_content(|zoom, _, _| {
                let (w, h) = (400. * zoom, 266. * zoom);
                // centred while the picture is smaller than the view
                div()
                    .flex_none()
                    .w(px(w.max(400.)))
                    .h(px(h.max(266.)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(SmoothImage::new("picture", scenery()[0].clone(), px(w), px(h)))
            });
        let combo = |id: &'static str, items: &[&str], selected: usize, change: fn(&mut State, usize)| {
            let this = this.clone();
            ComboBox::new(id)
                .items(items.iter().map(|s| s.to_string()))
                .selected_index(Some(selected))
                .on_change(move |i: &usize, _, cx| {
                    let i = *i;
                    set(&this, cx, |s| change(s, i))
                })
                .w_full()
        };
        let modes_names = SCROLL_MODES.map(|m| m.0);
        let visibility_names = VISIBILITY.map(|v| v.0);
        let heading = |text: &'static str| div().flex().justify_center().child(body(text));
        let panel = options(200.)
            .child(row(
                "ZoomMode",
                76.,
                combo("cmbZoomMode", &["Enabled", "Disabled"], zoom_disabled as usize, |s, i| s.zoom_disabled = i == 1),
            ))
            .child(row("ZoomFactor", 76., NumberBox::new("nbZoomFactor", &state.zoom).inline_spin_buttons().w_full()))
            .child(heading("ScrollMode"))
            .child(row("Horizontal", 76., combo("cmbHorizontalScrollMode", &modes_names, modes[0], |s, i| s.scroll_modes[0] = i)))
            .child(row("Vertical", 76., combo("cmbVerticalScrollMode", &modes_names, modes[1], |s, i| s.scroll_modes[1] = i)))
            .child(heading("ScrollbarVisibility"))
            .child(row(
                "Horizontal",
                76.,
                combo("cmbHorizontalScrollBarVisibility", &visibility_names, visibility[0], |s, i| s.visibility[0] = i),
            ))
            .child(row(
                "Vertical",
                76.,
                combo("cmbVerticalScrollBarVisibility", &visibility_names, visibility[1], |s, i| s.visibility[1] = i),
            ));
        let subs = [
            ("ZoomMode", if zoom_disabled { "Disabled" } else { "Enabled" }.to_string()),
            ("HorizontalScrollMode", modes_names[modes[0]].to_string()),
            ("VerticalScrollMode", modes_names[modes[1]].to_string()),
            ("HorizontalScrollBarVisibility", visibility_names[visibility[0]].to_string()),
            ("VerticalScrollBarVisibility", visibility_names[visibility[1]].to_string()),
        ];
        self.example(
            "scroll-view-content",
            sample(include_str!("../../samples/ScrollViewContentInside.txt"), &subs),
            described(
                "This ScrollView allows horizontal and vertical scrolling, as well as zooming. Change the settings on the right to alter those capabilities or the built-in scrollbars' visibility.",
                view,
            ),
            None,
            Some(panel.into_any_element()),
            cx,
        )
    }

    fn scroll_view_velocity(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.scroll_view;
        let images = [
            (scenery()[1].clone(), 266.),
            (scenery()[2].clone(), 266.),
            (scenery()[3].clone(), 266.),
            (treetops(), 265.),
            (scenery()[4].clone(), 268.),
            (scenery()[0].clone(), 266.),
        ];
        let view = ScrollView::new("scrollView2")
            .state(&state.velocity_view)
            .tab_stop(true)
            .w(px(400.))
            .h(px(300.))
            .child(pictures(images));
        let panel = options(200.).child(row(
            "Vertical velocity",
            97.,
            NumberBox::new("nbVerticalVelocity", &state.velocity).inline_spin_buttons().w_full(),
        ));
        let velocity = state.last_velocity.to_string();
        self.example(
            "scroll-view-velocity",
            sample(include_str!("../../samples/ScrollViewConstantVelocity.txt"), &[("Velocity", format!("{velocity}."))]),
            described(
                "Set the vertical velocity to a value greater than 30 to scroll down, or a value smaller than -30 to scroll up at a constant speed.",
                view,
            ),
            None,
            Some(panel.into_any_element()),
            cx,
        )
    }

    fn scroll_view_animation(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let state = &self.scroll_view;
        let kind = state.animation;
        let duration = state.duration.read(cx).value();
        let duration = if duration.is_finite() { duration as u64 } else { 1500 };
        let view = ScrollView::new("scrollView3")
            .state(&state.animated)
            .tab_stop(true)
            .w(px(400.))
            .h(px(300.))
            .child(pictures((1..=8).map(|n| (landscape(n), 268.))));
        let pick = this.clone();
        let combo = ComboBox::new("cmbVerticalAnimation")
            .items(ANIMATIONS.map(String::from))
            .selected_index(Some(kind))
            .on_change(move |i: &usize, _, cx| {
                let i = *i;
                set(&pick, cx, |s| s.animation = i)
            })
            .w_full();
        let animated = state.animated.clone();
        let button = Button::new("btnScrollWithAnimation").label("Scroll with animation").w_full().on_click(move |_, _, cx| {
            animated.update(cx, |view, cx| {
                let (x, y) = view.offset();
                let max = view.scrollable().1;
                let target = if y > max / 2. { max / 5. } else { 4. * max / 5. };
                let frames = animation_frames(kind, x, y, target);
                let animation = ScrollingAnimation::KeyFrames { duration: Duration::from_millis(duration), frames };
                view.scroll_to(x, target, animation, cx);
            });
        });
        let panel = options(320.)
            .child(row("Scroll with animation", 164., combo))
            .child(row(
                "Animation duration (msec)",
                164.,
                NumberBox::new("nbAnimationDuration", &state.duration).inline_spin_buttons().w_full(),
            ))
            .child(button);
        let code: SharedString = match kind {
            0 => format!("ScrollingAnimation::KeyFrames {{ duration: Duration::from_millis({duration}), frames: vec![end] }}"),
            _ => format!(
                "ScrollingAnimation::KeyFrames {{ duration: Duration::from_millis({duration}), frames: {}() }}",
                ANIMATIONS[kind].to_lowercase()
            ),
        }
        .into();
        self.example(
            "scroll-view-animation",
            sample(include_str!("../../samples/ScrollViewCustomAnimation.txt"), &[("Animation", code.to_string())]).wide_options(),
            described(
                "Pick an animation type and its duration and then click the button on the right to launch a programmatic scroll.",
                view,
            ),
            None,
            Some(panel.into_any_element()),
            cx,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn velocity_skips_the_dead_band() {
        assert_eq!(velocity_for(40., 30., true, false), 40.);
        assert_eq!(velocity_for(20., 30., true, false), 30.);
        assert_eq!(velocity_for(20., 30., false, false), -30.);
        assert_eq!(velocity_for(-20., -30., false, true), -30.);
        assert_eq!(velocity_for(50., 40., false, true), -30.);
    }

    #[test]
    fn accordion_swings_ever_less() {
        let frames = animation_frames(1, 0., 0., 100.);
        let marks = [(0.6, 110.), (0.8, 95.), (0.9, 102.5), (1., 100.)];
        assert_eq!(frames.len(), marks.len());
        for (frame, (progress, offset)) in frames.iter().zip(marks) {
            assert!((frame.progress - progress).abs() < 1e-5);
            assert_eq!(frame.offset.1, offset);
        }
    }
}
