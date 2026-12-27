use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, ElementId, FocusHandle, InteractiveElement as _, IntoElement, ParentElement, Pixels, Point, RenderOnce, Styled as _,
    Window, anchored, deferred, px,
};

use web_time::Instant;

use crate::PopupThemeTransition;
use crate::visual::{POPUP, motion_ms, on_deactivate};
use crate::zoom::div;

type Closed = Rc<dyn Fn(&mut Window, &mut App)>;

/// A WinUI 3 `Popup`: content drawn over everything else, `offset` away from
/// where the popup itself sits in its parent. It has no look of its own.
#[derive(IntoElement)]
pub struct Popup {
    id: ElementId,
    open: bool,
    offset: Point<Pixels>,
    light_dismiss: bool,
    transition: Option<PopupThemeTransition>,
    on_closed: Option<Closed>,
    children: Vec<AnyElement>,
}

struct PopupState {
    focus: FocusHandle,
    // what had the focus before a light-dismiss popup took it
    open: Option<Option<FocusHandle>>,
    // when it last opened or closed
    changed: Option<Instant>,
}

impl Popup {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self { id: id.into(), open: false, offset: Point::default(), light_dismiss: false, transition: None, on_closed: None, children: Vec::new() }
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// `HorizontalOffset`.
    pub fn horizontal_offset(mut self, offset: impl Into<Pixels>) -> Self {
        self.offset.x = offset.into();
        self
    }

    /// `VerticalOffset`.
    pub fn vertical_offset(mut self, offset: impl Into<Pixels>) -> Self {
        self.offset.y = offset.into();
        self
    }

    /// `IsLightDismissEnabled`: a press outside, Escape or the window losing
    /// focus closes it, through [`on_closed`](Self::on_closed).
    pub fn light_dismiss(mut self, light_dismiss: bool) -> Self {
        self.light_dismiss = light_dismiss;
        self
    }

    /// `ChildTransitions` with a `PopupThemeTransition`: it slides and fades in,
    /// and fades out. Keep giving it its children while it is closed.
    pub fn transition(mut self, transition: PopupThemeTransition) -> Self {
        self.transition = Some(transition);
        self
    }

    /// Called when a light dismiss asks the popup to close: set `open` to false.
    pub fn on_closed(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_closed = Some(Rc::new(handler));
        self
    }
}

impl ParentElement for Popup {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Popup {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // takes no room in its parent, like an empty Popup element in a Grid cell
        let place = div().absolute().top_0().left_0();
        let state = window.use_keyed_state(self.id.clone(), cx, |_, cx| PopupState { focus: cx.focus_handle(), open: None, changed: None });
        let now = Instant::now();
        let transition = self.transition.filter(|_| motion_ms(1, cx) > 0);
        let ms = |changed: Option<Instant>| changed.map_or(f32::MAX, |at| now.saturating_duration_since(at).as_secs_f32() * 1000.);
        if !self.open {
            if let Some(before) = state.update(cx, |s, _| s.open.take()) {
                state.update(cx, |s, _| s.changed = Some(now));
                let ours = state.read(cx).focus.contains_focused(window, cx);
                if let Some(before) = before.filter(|_| ours) {
                    before.focus(window, cx);
                }
            }
            let gone = ms(state.read(cx).changed) / PopupThemeTransition::CLOSE_MS;
            if transition.is_none() || gone >= 1. {
                return place;
            }
            window.request_animation_frame();
            let content = div()
                .absolute()
                .left(self.offset.x)
                .top(self.offset.y)
                .opacity(1. - gone)
                .children(self.children)
                .child(div().absolute().inset_0().occlude());
            return place.child(deferred(div().absolute().size(px(0.)).child(content)).with_priority(POPUP));
        }
        let focus = state.read(cx).focus.clone();
        if state.read(cx).open.is_none() {
            let before = window.focused(cx);
            state.update(cx, |s, _| {
                s.open = Some(before);
                s.changed = Some(now);
            });
            if self.light_dismiss {
                focus.focus(window, cx);
            }
        }

        let ms = ms(state.read(cx).changed);
        let (away, opacity) = match transition {
            Some(transition) if ms < PopupThemeTransition::OPEN_MS => {
                window.request_animation_frame();
                transition.frame(ms)
            }
            _ => (Point::default(), 1.),
        };

        let close = self.on_closed.filter(|_| self.light_dismiss);
        if let Some(close) = close.clone() {
            on_deactivate(&self.id, window, cx, move |window, cx| close(window, cx));
        }
        let layer = close.clone().map(|close| {
            let viewport = window.viewport_size();
            let layer = div().w(viewport.width).h(viewport.height).occlude().on_any_mouse_down(move |_, window, cx| {
                cx.stop_propagation();
                close(window, cx);
            });
            deferred(anchored().position(Point::default()).child(layer)).with_priority(POPUP)
        });
        let content = div()
            .absolute()
            .left(self.offset.x + away.x)
            .top(self.offset.y + away.y)
            .opacity(opacity)
            .track_focus(&focus)
            .occlude()
            .on_key_down(move |e, window, cx| {
                if let Some(close) = close.as_ref().filter(|_| e.keystroke.key == "escape") {
                    cx.stop_propagation();
                    close(window, cx);
                }
            })
            .children(self.children);
        place.children(layer).child(deferred(div().absolute().size(px(0.)).child(content)).with_priority(POPUP))
    }
}
