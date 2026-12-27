use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, RenderOnce, SharedString, Styled,
    WeakEntity, Window, px,
};
use gpui_kit_winui::{ActiveWinUiTheme as _, NumberBox, NumberBoxChanged, NumberBoxState, ProgressBar, RadioButton, tokens::keys};

use crate::{Gallery, body, sample};
use gpui_kit_winui::zoom::div;

/// State the page's samples keep between frames.
#[derive(Default)]
pub(crate) struct State {
    /// The indeterminate sample's option: 0 running, 1 paused, 2 error.
    indeterminate_state: usize,
    /// The determinate sample's value, for its XAML.
    value: f64,
}

impl Gallery {
    pub(crate) fn progress_bar_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let choice = self.progress_bar.indeterminate_state;
        let (paused, error) = (choice == 1, choice == 2);
        let height = cx.winui().number(keys::PROGRESS_BAR_MIN_HEIGHT);
        let indeterminate = self.example(
            "progress-bar-indeterminate",
            sample(
                include_str!("../../samples/ProgressBarIndeterminate.txt"),
                &[("ShowPaused", if paused { "True" } else { "False" }.into()), ("ShowError", if error { "True" } else { "False" }.into())],
            ),
            div().flex_1().child(self.lifted(choice == 0, div().w(px(130.)).h(px(height)).ml(px(10.)).mt(px(10.)), move || {
                ProgressBar::new("progress-bar-indeterminate").indeterminate(true).show_paused(paused).show_error(error).into_any_element()
            })),
            None,
            Some(
                div()
                    .flex()
                    .flex_col()
                    .child(body("Progress state").mb(px(8.)))
                    .children(["Running", "Paused", "Error"].into_iter().enumerate().map(|(i, label)| {
                        let this = this.clone();
                        RadioButton::new(SharedString::from(format!("progress-state-{i}"))).label(label).checked(choice == i).on_click(
                            move |_, cx| {
                                this.update(cx, |g, cx| {
                                    g.progress_bar.indeterminate_state = i;
                                    cx.notify();
                                })
                                .ok();
                            },
                        )
                    }))
                    .into_any_element(),
            ),
            cx,
        );
        let determinate = self.example(
            "progress-bar-determinate",
            sample(
                include_str!("../../samples/ProgressBarDeterminate.txt"),
                &[("DeterminateProgressValue", self.progress_bar.value.to_string())],
            ),
            ProgressDemo { gallery: this },
            None,
            None,
            cx,
        );
        vec![indeterminate, determinate]
    }
}

/// The determinate sample's bar and its NumberBox. The NumberBox needs a
/// window to be created, so the demo lives in keyed state and writes its value
/// back to the page for the sample's XAML.
#[derive(IntoElement)]
struct ProgressDemo {
    gallery: WeakEntity<Gallery>,
}

impl RenderOnce for ProgressDemo {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        window.use_keyed_state("progress-bar-determinate-demo", cx, |window, cx| DeterminateDemo::new(self.gallery.clone(), window, cx))
    }
}

struct DeterminateDemo {
    gallery: WeakEntity<Gallery>,
    number: Entity<NumberBoxState>,
}

impl DeterminateDemo {
    fn new(gallery: WeakEntity<Gallery>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let number = cx.new(|cx| NumberBoxState::new(window, cx).range(0., 100.).with_value(0., window, cx));
        cx.subscribe(&number, |this, entity, _: &NumberBoxChanged, cx| {
            let value = entity.read(cx).value();
            this.gallery
                .update(cx, |g, cx| {
                    g.progress_bar.value = if value.is_nan() { 0. } else { value };
                    cx.notify();
                })
                .ok();
            cx.notify();
        })
        .detach();
        Self { gallery, number }
    }
}

impl Render for DeterminateDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let value = self.number.read(cx).value();
        let value = if value.is_nan() { 0. } else { value };
        div()
            .flex()
            .items_center()
            .child(ProgressBar::new("progress-bar-determinate-bar").value(value).w(px(130.)))
            .child(body("Progress").mx(px(10.)))
            .child(NumberBox::new("ProgressValue", &self.number).inline_spin_buttons().min_w(px(120.)))
    }
}
