use std::sync::Arc;
use std::time::Duration;

use web_time::Instant;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Bounds, ElementId, Pixels, canvas, deferred, InteractiveElement as _, IntoElement, ParentElement, Refineable as _, RenderOnce, StatefulInteractiveElement as _,
    StyleRefinement, Styled, Window, div, px,
};

use crate::ActiveWinUiTheme as _;
use crate::app_bar_button::{COMPACT_HEIGHT, MIN_HEIGHT};
use crate::tokens::keys;
use crate::visual::{CommonState, Ease, ScalarTrack, VisualState, motion_ms, track_pointer};
use crate::{AppBarButton, AppBarSeparator, AppBarToggleButton};

// ControlNormalAnimationDuration opens, ControlFastAnimationDuration closes, both ControlFastOutSlowInKeySpline.
const OPEN_MS: u32 = 250;
const CLOSE_MS: u32 = 167;
const EASE: Ease = Ease::Bezier([0., 0., 0., 1.]);
// EllipsisButton: AppBarExpandButtonThemeWidth, its inner border margin 2,6,6,6 and the 20px E712 glyph.
const MORE_WIDTH: f32 = 48.;
const MORE_GLYPH: &str = "\u{e712}";

/// One of a [`CommandBar`]'s primary commands.
pub enum AppBarCommand {
    Button(AppBarButton),
    Toggle(AppBarToggleButton),
    Separator(AppBarSeparator),
}

impl From<AppBarButton> for AppBarCommand {
    fn from(button: AppBarButton) -> Self {
        Self::Button(button)
    }
}

impl From<AppBarToggleButton> for AppBarCommand {
    fn from(button: AppBarToggleButton) -> Self {
        Self::Toggle(button)
    }
}

impl From<AppBarSeparator> for AppBarCommand {
    fn from(separator: AppBarSeparator) -> Self {
        Self::Separator(separator)
    }
}

/// A WinUI 3 CommandBar in its default Compact display mode: the primary
/// commands as icons, and a "more" button that opens the bar to show their
/// labels. Secondary (overflow) commands are not built.
#[derive(IntoElement)]
pub struct CommandBar {
    id: ElementId,
    primary: Vec<AppBarCommand>,
    style: StyleRefinement,
}

impl CommandBar {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self { id: id.into(), primary: Vec::new(), style: StyleRefinement::default() }
    }

    pub fn primary_command(mut self, command: impl Into<AppBarCommand>) -> Self {
        self.primary.push(command.into());
        self
    }
}

impl Styled for CommandBar {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

#[derive(Default)]
struct BarState {
    open: bool,
    // 0 closed, 1 open
    progress: Option<ScalarTrack>,
    // the content's own size this frame: the slot's width, the open height
    size: (f32, f32),
}

impl BarState {
    fn set_open(&mut self, open: bool, cx: &App) {
        if self.open == open {
            return;
        }
        let now = Instant::now();
        let from = self.progress.as_ref().map_or(if self.open { 1. } else { 0. }, |t| t.value(now));
        let (to, ms) = if open { (1., OPEN_MS) } else { (0., CLOSE_MS) };
        self.open = open;
        self.progress = Some(ScalarTrack { from, to, start: now, duration: Duration::from_millis(motion_ms(ms, cx) as u64), ease: EASE });
    }
}

impl RenderOnce for CommandBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = Arc::new(self.id.clone());
        let state = window.use_keyed_state(ElementId::NamedChild(key.clone(), "winui-command-bar".into()), cx, |_, _| BarState::default());
        let now = Instant::now();
        let (open, progress, (width, content_h)) = {
            let s = state.read(cx);
            (s.open, s.progress.as_ref().map_or(if s.open { 1. } else { 0. }, |t| t.value(now)), s.size)
        };
        let animating = state.read(cx).progress.as_ref().is_some_and(|t| t.t(now) < 1.);
        if animating {
            window.request_animation_frame();
        }
        // the open bar is as tall as its labels need, at least AppBarThemeMinHeight
        let open_h = content_h.max(MIN_HEIGHT);
        let height = COMPACT_HEIGHT + (open_h - COMPACT_HEIGHT) * progress;
        let more_id = ElementId::NamedChild(key.clone(), "winui-command-bar-more".into());
        let visual = VisualState::of(&more_id, window, cx);
        let t = cx.winui();
        let radius = t.radius(keys::CONTROL_CORNER_RADIUS);
        let (bg, border) = if open {
            (t.color(keys::COMMAND_BAR_BACKGROUND_OPEN), Some(t.color(keys::COMMAND_BAR_BORDER_BRUSH_OPEN)))
        } else {
            (t.color(keys::COMMAND_BAR_BACKGROUND), None)
        };
        let symbol = t.symbol_font();

        // CommandBar::OnCommandExecuted: a primary command closes the bar
        let closer = |state: &gpui_kit::Entity<BarState>| {
            let state = state.clone();
            move |cx: &mut App| state.update(cx, |s, cx| s.set_open(false, cx))
        };
        let commands = self.primary.into_iter().map(|command| match command {
            AppBarCommand::Button(mut button) => {
                let inner = button.on_click.take();
                let close = closer(&state);
                button.on_click = Some(std::rc::Rc::new(move |e, w, cx| {
                    close(cx);
                    if let Some(inner) = inner.as_ref() {
                        inner(e, w, cx);
                    }
                }));
                button.compact(!open).into_any_element()
            }
            AppBarCommand::Toggle(mut button) => {
                let inner = button.on_click.take();
                let close = closer(&state);
                button.on_click = Some(std::rc::Rc::new(move |checked, w, cx| {
                    close(cx);
                    if let Some(inner) = inner.as_ref() {
                        inner(checked, w, cx);
                    }
                }));
                button.compact(!open).into_any_element()
            }
            AppBarCommand::Separator(separator) => separator.compact(!open).into_any_element(),
        });

        let fill = match visual.read(cx).common(false) {
            CommonState::Pressed => t.color(keys::SUBTLE_FILL_COLOR_TERTIARY),
            CommonState::PointerOver => t.color(keys::SUBTLE_FILL_COLOR_SECONDARY),
            _ => t.color(keys::SUBTLE_FILL_COLOR_TRANSPARENT),
        };
        let toggle = state.clone();
        let more = track_pointer(
            div()
                .id(more_id)
                .relative()
                .flex_none()
                .w(px(MORE_WIDTH))
                .min_h(px(COMPACT_HEIGHT))
                .child(div().absolute().left(px(2.)).top(px(6.)).right(px(6.)).bottom(px(6.)).rounded(radius).bg(fill))
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right(px(4.))
                        .top_0()
                        .h(px(COMPACT_HEIGHT))
                        .flex()
                        .items_center()
                        .justify_center()
                        .font_family(symbol)
                        .text_size(px(20.))
                        .line_height(px(20.))
                        .child(MORE_GLYPH),
                )
                .on_click(move |_, _, cx| toggle.update(cx, |s, cx| s.set_open(!s.open, cx))),
            &visual,
        );

        let probe = {
            let state = state.clone();
            canvas(
                move |bounds: Bounds<Pixels>, window, cx| {
                    let size = (bounds.size.width.as_f32(), bounds.size.height.as_f32());
                    if state.read(cx).size != size {
                        state.update(cx, |s, _| s.size = size);
                        window.refresh();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
        };
        // buttons stretch to the tallest, as in the template's horizontal StackPanel
        // positioned, so it takes its own width rather than the bar's
        let content = div().absolute().top_0().left_0().flex().pl(px(4.)).child(probe).children(commands).child(more);

        let dismiss = state.clone();
        // the open border sits outside the content
        let b = if border.is_some() { 2. } else { 0. };
        let mut bar = div()
            .id(self.id)
            .flex_none()
            .w(px(width + b))
            .h(px(height + b))
            .overflow_hidden()
            .rounded(radius)
            .bg(bg)
            .when_some(border, |d, border| d.border_1().border_color(border))
            .on_mouse_down_out(move |_, _, cx| dismiss.update(cx, |s, cx| s.set_open(false, cx)))
            .child(content);
        bar.style().refine(&self.style);
        // CommandBar keeps its compact height in layout and opens down over what follows,
        // out of any clipping parent
        let overlay = open || animating;
        div()
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(COMPACT_HEIGHT))
            .map(|d| {
                let bar = bar.absolute().top_0().left_0();
                if overlay { d.child(deferred(bar).with_priority(1)) } else { d.child(bar) }
            })
    }
}
