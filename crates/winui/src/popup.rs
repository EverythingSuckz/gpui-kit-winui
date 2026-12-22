use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, ElementId, FocusHandle, InteractiveElement as _, IntoElement, ParentElement, Pixels, Point, RenderOnce, Styled as _,
    Window, anchored, deferred, div, px,
};

use crate::visual::{POPUP, on_deactivate};

type Closed = Rc<dyn Fn(&mut Window, &mut App)>;

/// A WinUI 3 `Popup`: content drawn over everything else, `offset` away from
/// where the popup itself sits in its parent. It has no look of its own.
#[derive(IntoElement)]
pub struct Popup {
    id: ElementId,
    open: bool,
    offset: Point<Pixels>,
    light_dismiss: bool,
    on_closed: Option<Closed>,
    children: Vec<AnyElement>,
}

struct PopupState {
    focus: FocusHandle,
    // what had the focus before a light-dismiss popup took it
    open: Option<Option<FocusHandle>>,
}

impl Popup {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self { id: id.into(), open: false, offset: Point::default(), light_dismiss: false, on_closed: None, children: Vec::new() }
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
        let state = window.use_keyed_state(self.id.clone(), cx, |_, cx| PopupState { focus: cx.focus_handle(), open: None });
        if !self.open {
            if let Some(before) = state.update(cx, |s, _| s.open.take()) {
                let ours = state.read(cx).focus.contains_focused(window, cx);
                if let Some(before) = before.filter(|_| ours) {
                    before.focus(window, cx);
                }
            }
            return place;
        }
        let focus = state.read(cx).focus.clone();
        if state.read(cx).open.is_none() {
            let before = window.focused(cx);
            state.update(cx, |s, _| s.open = Some(before));
            if self.light_dismiss {
                focus.focus(window, cx);
            }
        }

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
            .left(self.offset.x)
            .top(self.offset.y)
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
