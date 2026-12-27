//! WinUI's SplitView.
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use web_time::Instant;

use gpui_kit::base::FocusTrapElement as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, ElementId, FocusHandle, Hsla, IntoElement, MouseButton, ParentElement, Pixels, Point, RenderOnce, Size,
    StyleRefinement, Window, anchored,
    canvas, deferred, point, px, size,
};

use crate::ActiveWinUiTheme as _;
use crate::tokens::keys;
use crate::visual::{Ease, VisualState, motion_ms};
use crate::zoom::div;

/// How the pane of a [`SplitView`] shares space with the content.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SplitViewDisplayMode {
    /// Hidden until opened, then over the content.
    #[default]
    Overlay,
    /// Hidden until opened, then beside the content.
    Inline,
    /// A compact strip that opens over the content.
    CompactOverlay,
    /// A compact strip that opens beside the content.
    CompactInline,
}

/// The side a [`SplitView`]'s pane is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SplitViewPanePlacement {
    #[default]
    Left,
    Right,
}

type OpenHandler = Rc<dyn Fn(&bool, &mut Window, &mut App)>;
type Dismiss = Rc<dyn Fn(&mut Window, &mut App)>;

// KeyTimes and KeySplines of the DisplayModeStates transitions in DefaultSplitViewStyle
const OVERLAY_OPEN_MS: u32 = 350;
const OVERLAY_CLOSE_MS: u32 = 120;
const OVERLAY_EASE: Ease = Ease::Bezier([0.1, 0.9, 0.2, 1.0]);
const INLINE_OPEN_MS: u32 = 200; // SplitViewPaneAnimationOpenDuration
const INLINE_CLOSE_MS: u32 = 100; // SplitViewPaneAnimationCloseDuration
const INLINE_EASE: Ease = Ease::Bezier([0.0, 0.35, 0.15, 1.0]);
// BrushTransition's default duration
const BACKGROUND_MS: u32 = 150;
// above NavigationView's overlay pane, below popups opened from inside the pane
const DISMISS_PRIORITY: usize = 3;

/// The DisplayModeStates visual states.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Closed,
    ClosedCompact(SplitViewPanePlacement),
    OpenOverlay(SplitViewPanePlacement),
    OpenInline(SplitViewPanePlacement),
    OpenCompactOverlay(SplitViewPanePlacement),
}

impl Mode {
    // g_visualStateTable in SplitView_Partial.cpp
    fn of(display: SplitViewDisplayMode, side: SplitViewPanePlacement, open: bool) -> Self {
        use SplitViewDisplayMode as D;
        match (display, open) {
            (D::Overlay | D::Inline, false) => Self::Closed,
            (D::CompactOverlay | D::CompactInline, false) => Self::ClosedCompact(side),
            (D::Overlay, true) => Self::OpenOverlay(side),
            (D::Inline | D::CompactInline, true) => Self::OpenInline(side),
            (D::CompactOverlay, true) => Self::OpenCompactOverlay(side),
        }
    }

    fn open(self) -> bool {
        !matches!(self, Self::Closed | Self::ClosedCompact(_))
    }

    fn overlays(self) -> bool {
        matches!(self, Self::OpenOverlay(_) | Self::OpenCompactOverlay(_))
    }

    fn side(self) -> Option<SplitViewPanePlacement> {
        match self {
            Self::Closed => None,
            Self::ClosedCompact(s) | Self::OpenOverlay(s) | Self::OpenInline(s) | Self::OpenCompactOverlay(s) => Some(s),
        }
    }

    /// The settled PaneClipRectangleTransform.TranslateX.
    fn clip(self, open: f32, compact: f32) -> f32 {
        match self {
            Self::ClosedCompact(side) => direction(side) * (open - compact),
            _ => 0.,
        }
    }

    /// The width the content gives up on the left and on the right.
    fn insets(self, open: f32, compact: f32) -> (f32, f32) {
        let width = match self {
            Self::ClosedCompact(_) | Self::OpenCompactOverlay(_) => compact,
            Self::OpenInline(_) => open,
            Self::Closed | Self::OpenOverlay(_) => 0.,
        };
        match self.side() {
            Some(SplitViewPanePlacement::Right) => (0., width),
            _ => (width, 0.),
        }
    }
}

// which way the pane leaves
fn direction(side: SplitViewPanePlacement) -> f32 {
    match side {
        SplitViewPanePlacement::Left => -1.,
        SplitViewPanePlacement::Right => 1.,
    }
}

/// One VisualTransition: each pair is the TranslateX it starts and ends at.
#[derive(Clone, Copy)]
struct Transition {
    start: Instant,
    ms: u32,
    ease: Ease,
    side: SplitViewPanePlacement,
    pane: (f32, f32),
    clip: (f32, f32),
    content: (f32, f32),
    layer: bool,
}

impl Transition {
    /// The transition the template has from one state to the other; any other
    /// change of state snaps. `now_at` is the pane's and the clip's current
    /// offsets, where the tracks without a first keyframe start.
    fn between(from: Mode, to: Mode, open: f32, compact: f32, now_at: (f32, f32), now: Instant) -> Option<Self> {
        use Mode as M;
        use SplitViewPanePlacement::Left;
        let side = to.side().or(from.side())?;
        if from.side().is_some_and(|s| s != side) {
            return None;
        }
        let k = direction(side);
        let still = (0., 0.);
        let (ms, ease, pane, clip, content) = match (from, to) {
            (M::Closed, M::OpenOverlay(_)) => (OVERLAY_OPEN_MS, OVERLAY_EASE, (k * open, 0.), (-k * open, 0.), still),
            (M::ClosedCompact(_), M::OpenCompactOverlay(_)) => {
                (OVERLAY_OPEN_MS, OVERLAY_EASE, still, (k * (open - compact), 0.), still)
            }
            (M::OpenOverlay(_), M::Closed) => (OVERLAY_CLOSE_MS, OVERLAY_EASE, (now_at.0, k * open), (now_at.1, -k * open), still),
            (M::OpenCompactOverlay(_), M::ClosedCompact(_)) => {
                (OVERLAY_CLOSE_MS, OVERLAY_EASE, still, (0., k * (open - compact)), still)
            }
            (M::OpenInline(_), M::Closed) => {
                let clip_to = if side == Left { compact - open } else { -open };
                (INLINE_CLOSE_MS, INLINE_EASE, (now_at.0, k * open), (now_at.1, clip_to), (-k * open, 0.))
            }
            (M::Closed, M::OpenInline(_)) => (INLINE_OPEN_MS, INLINE_EASE, (k * open, 0.), (k * open, 0.), (k * open, 0.)),
            (M::ClosedCompact(_), M::OpenInline(_)) => {
                // only the left placement moves the content
                let content = if side == Left { (compact - open, 0.) } else { still };
                (INLINE_OPEN_MS, INLINE_EASE, still, (k * (open - compact), 0.), content)
            }
            (M::OpenInline(_), M::ClosedCompact(_)) if side == Left => {
                (INLINE_OPEN_MS, INLINE_EASE, still, (0., compact - open), (open - compact, 0.))
            }
            (M::OpenInline(_), M::ClosedCompact(_)) => (INLINE_CLOSE_MS, INLINE_EASE, still, (now_at.1, open - compact), still),
            _ => return None,
        };
        Some(Self { start: now, ms, ease, side, pane, clip, content, layer: from.overlays() || to.overlays() })
    }

    fn progress(&self, now: Instant) -> f32 {
        if self.ms == 0 {
            return 1.;
        }
        (now.saturating_duration_since(self.start).as_secs_f32() / Duration::from_millis(self.ms as u64).as_secs_f32()).min(1.)
    }

    /// The pane's, the clip's and the content's offsets now.
    fn at(&self, now: Instant) -> (f32, f32, f32) {
        let e = self.ease.apply(self.progress(now));
        let lerp = |(a, b): (f32, f32)| a + (b - a) * e;
        (lerp(self.pane), lerp(self.clip), lerp(self.content))
    }
}

struct State {
    mode: Option<Mode>,
    lengths: (f32, f32),
    transition: Option<Transition>,
    pane_focus: FocusHandle,
    previous_focus: Option<FocusHandle>,
    bounds: Bounds<Pixels>,
    viewport: Size<Pixels>,
}

/// A WinUI 3 SplitView: a pane beside or over the content. The caller holds
/// whether it is open, and hears of light dismissal through
/// [`on_pane_open_change`](Self::on_pane_open_change).
#[derive(IntoElement)]
pub struct SplitView {
    id: ElementId,
    display_mode: SplitViewDisplayMode,
    placement: SplitViewPanePlacement,
    open: bool,
    open_length: Option<f32>,
    compact_length: Option<f32>,
    pane_background: Option<Hsla>,
    pane: Option<AnyElement>,
    content: Vec<AnyElement>,
    on_open_change: Option<OpenHandler>,
    style: StyleRefinement,
}

impl SplitView {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            display_mode: SplitViewDisplayMode::default(),
            placement: SplitViewPanePlacement::default(),
            open: false,
            open_length: None,
            compact_length: None,
            pane_background: None,
            pane: None,
            content: Vec::new(),
            on_open_change: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn display_mode(mut self, mode: SplitViewDisplayMode) -> Self {
        self.display_mode = mode;
        self
    }

    pub fn pane_placement(mut self, placement: SplitViewPanePlacement) -> Self {
        self.placement = placement;
        self
    }

    /// `IsPaneOpen`.
    pub fn pane_open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// `OpenPaneLength`, 320 by default.
    pub fn open_pane_length(mut self, length: f32) -> Self {
        self.open_length = Some(length);
        self
    }

    /// `CompactPaneLength`, 48 by default.
    pub fn compact_pane_length(mut self, length: f32) -> Self {
        self.compact_length = Some(length);
        self
    }

    pub fn pane_background(mut self, color: Hsla) -> Self {
        self.pane_background = Some(color);
        self
    }

    pub fn pane(mut self, pane: impl IntoElement) -> Self {
        self.pane = Some(pane.into_any_element());
        self
    }

    /// Asks for `IsPaneOpen` to change: `false` on light dismissal (a click
    /// outside the pane or Escape, in the overlay modes). Ignoring it keeps the
    /// pane open, like cancelling `PaneClosing`.
    pub fn on_pane_open_change(mut self, handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_open_change = Some(Rc::new(handler));
        self
    }
}

impl ParentElement for SplitView {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.content.extend(elements);
    }
}

impl Styled for SplitView {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for SplitView {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let now = Instant::now();
        let t = cx.winui();
        let open_length = self.open_length.unwrap_or_else(|| t.number(keys::SPLIT_VIEW_OPEN_PANE_THEME_LENGTH));
        let compact_length = self.compact_length.unwrap_or_else(|| t.number(keys::SPLIT_VIEW_COMPACT_PANE_THEME_LENGTH));
        let background = self.pane_background.unwrap_or_else(|| t.color(keys::SYSTEM_CONTROL_PAGE_BACKGROUND_CHROME_LOW_BRUSH));
        // DefaultSplitViewStyle uses the left pane's thickness for either placement
        let border = t.edges(keys::SPLIT_VIEW_LEFT_BORDER_THEME_THICKNESS);
        let border_color = t.color(keys::SYSTEM_CONTROL_FOREGROUND_TRANSPARENT_BRUSH);
        let radius = t.radius(keys::SPLIT_VIEW_PANE_ROOT_CORNER_RADIUS);

        let key = ElementId::NamedChild(Arc::new(self.id.clone()), "winui-split-view".into());
        let state = window.use_keyed_state(key, cx, |_, cx| State {
            mode: None,
            lengths: (0., 0.),
            transition: None,
            pane_focus: cx.focus_handle(),
            previous_focus: None,
            bounds: Bounds::default(),
            viewport: Size::default(),
        });

        let mode = Mode::of(self.display_mode, self.placement, self.open);
        let lengths = (open_length, compact_length);
        let light_dismiss_mode = matches!(self.display_mode, SplitViewDisplayMode::Overlay | SplitViewDisplayMode::CompactOverlay);
        let (old, old_lengths) = (state.read(cx).mode, state.read(cx).lengths);
        if old != Some(mode) || old_lengths != lengths {
            let reduced = motion_ms(1, cx) == 0;
            state.update(cx, |s, _| {
                s.mode = Some(mode);
                s.lengths = lengths;
                // new lengths are applied without transitions, as CSplitView::OnPropertyChanged does
                s.transition = old.filter(|old| *old != mode && old_lengths == lengths && !reduced).and_then(|old| {
                    let now_at = s.transition.map_or((0., old.clip(open_length, compact_length)), |t| {
                        let (pane, clip, _) = t.at(now);
                        (pane, clip)
                    });
                    Transition::between(old, mode, open_length, compact_length, now_at, now)
                });
            });
            // OnPaneOpening / OnPaneClosing: a light-dismissible pane takes the focus and gives it back
            if let Some(old) = old
                && old.open() != mode.open()
                && light_dismiss_mode
            {
                if mode.open() {
                    let focus = state.read(cx).pane_focus.clone();
                    let previous = window.focused(cx);
                    state.update(cx, |s, _| s.previous_focus = previous);
                    window.defer(cx, move |window, cx| {
                        focus.focus(window, cx);
                        window.on_next_frame(move |window, cx| {
                            window.focus_next(cx);
                            if !focus.contains_focused(window, cx) {
                                focus.focus(window, cx);
                            }
                        });
                    });
                } else if let Some(previous) = state.update(cx, |s, _| s.previous_focus.take()) {
                    window.defer(cx, move |window, cx| previous.focus(window, cx));
                }
            }
        }
        if state.read(cx).transition.is_some_and(|t| t.progress(now) >= 1.) {
            state.update(cx, |s, _| s.transition = None);
        }

        let s = state.read(cx);
        let (transition, pane_focus, bounds, viewport) = (s.transition, s.pane_focus.clone(), s.bounds, s.viewport);
        if transition.is_some() {
            window.request_animation_frame();
        }
        let (pane_x, clip_x, content_x) = transition.map_or((0., mode.clip(open_length, compact_length), 0.), |t| t.at(now));
        // a closing pane stays visible until its transition ends
        let side = mode.side().or(transition.map(|t| t.side));
        let layer = mode.overlays() || transition.is_some_and(|t| t.layer);
        let (left, right) = mode.insets(open_length, compact_length);
        let dismissible = mode.overlays();
        let dismiss: Option<Dismiss> = self.on_open_change.filter(|_| dismissible).map(|handler| {
            Rc::new(move |window: &mut Window, cx: &mut App| handler(&false, window, cx)) as Dismiss
        });

        // the content root: beside the pane, or under it
        let content = div()
            .relative()
            .flex_1()
            .min_w_0()
            .ml(px(left))
            .mr(px(right))
            .left(px(content_x))
            .flex()
            .flex_col()
            .children(std::mem::take(&mut self.content))
            .when(layer, |d| {
                // the light dismiss layer is transparent: SplitViewLightDismissOverlayBackground shows only on Xbox
                let release = |dismiss: Option<Dismiss>| {
                    move |_: &gpui_kit::MouseUpEvent, window: &mut Window, cx: &mut App| {
                        cx.stop_propagation();
                        if let Some(dismiss) = dismiss.as_ref() {
                            dismiss(window, cx);
                        }
                    }
                };
                d.child(
                    div()
                        .id("winui-split-view-dismiss")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .on_mouse_up(MouseButton::Left, release(dismiss.clone()))
                        .on_mouse_up(MouseButton::Right, release(dismiss.clone())),
                )
            });

        let pane = side.map(|side| {
            let visual = VisualState::of(&self.id, window, cx);
            let ms = motion_ms(BACKGROUND_MS, cx);
            let (color, fading) = visual.update(cx, |v, _| (v.color("pane-background", background, ms, now), v.animating(now)));
            if fading {
                window.request_animation_frame();
            }
            // the part of the pane its clip rectangle leaves, in the pane's own coordinates
            let from = clip_x.max(0.).min(open_length);
            let to = (open_length + clip_x).min(open_length).max(from);
            let root = div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(-from))
                .w(px(open_length))
                .rounded(radius)
                .border_color(border_color)
                .border_l(border[0])
                .border_t(border[1])
                .border_r(border[2])
                .border_b(border[3])
                .flex()
                .flex_col()
                // inset_0 stops at the border: BackgroundSizing="InnerBorderEdge"
                .child(div().absolute().inset_0().rounded(radius).bg(color))
                .children(self.pane.take().map(|pane| div().relative().flex_1().min_h_0().flex().flex_col().child(pane)));
            let root = if mode.open() && light_dismiss_mode {
                root.focus_trap("winui-split-view-pane", &pane_focus).into_any_element()
            } else {
                root.id("winui-split-view-pane").into_any_element()
            };
            let clip = div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(pane_x + from))
                .w(px(to - from))
                .overflow_hidden()
                .occlude()
                .child(root);
            div()
                .absolute()
                .inset_0()
                .flex()
                // an OpenPaneLength past the control's width is cut to it; a moving pane isn't
                .when(transition.is_none(), |d| d.overflow_hidden())
                .when(side == SplitViewPanePlacement::Right, |d| d.child(div().flex_1()))
                .child(div().relative().flex_none().h_full().w(px(open_length)).child(clip))
        });

        // tracks the control's bounds: a resize light-dismisses, and the outer dismiss layer goes around them
        let probe = {
            let state = state.clone();
            let dismiss = dismiss.clone();
            canvas(
                move |now_bounds, window, cx| {
                    let now_viewport = window.viewport_size();
                    let (bounds, viewport) = (state.read(cx).bounds, state.read(cx).viewport);
                    if bounds == now_bounds && viewport == now_viewport {
                        return;
                    }
                    let resized = bounds.size != Size::default() && (bounds.size != now_bounds.size || viewport != now_viewport);
                    state.update(cx, |s, _| {
                        s.bounds = now_bounds;
                        s.viewport = now_viewport;
                    });
                    window.request_animation_frame();
                    if resized && let Some(dismiss) = dismiss.clone() {
                        window.defer(cx, move |window, cx| dismiss(window, cx));
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
        };

        // SetupOuterDismissLayer: four pieces of the window around the control
        let outer = dismiss.clone().filter(|_| bounds.size != Size::default()).map(|dismiss| {
            let zero = px(0.);
            let piece = |id: &'static str, origin: Point<Pixels>, area: Size<Pixels>| {
                let dismiss = dismiss.clone();
                (area.width > zero && area.height > zero).then(|| {
                    let piece = div().id(id).w(area.width).h(area.height).occlude().on_any_mouse_down(move |_, window, cx| {
                        cx.stop_propagation();
                        dismiss(window, cx);
                    });
                    deferred(anchored().position(origin).child(piece)).with_priority(DISMISS_PRIORITY)
                })
            };
            let (top, bottom) = (bounds.top().max(zero), bounds.bottom().min(viewport.height));
            [
                piece("winui-split-view-above", Point::default(), size(viewport.width, top)),
                piece("winui-split-view-below", point(zero, bottom), size(viewport.width, viewport.height - bottom)),
                piece("winui-split-view-before", point(zero, top), size(bounds.left(), bottom - top)),
                piece("winui-split-view-after", point(bounds.right(), top), size(viewport.width - bounds.right(), bottom - top)),
            ]
        });

        let mut root = div()
            .id(self.id)
            .relative()
            .size_full()
            .flex()
            .on_key_down(move |e, window, cx| {
                if e.keystroke.key == "escape"
                    && !e.keystroke.modifiers.modified()
                    && let Some(dismiss) = dismiss.as_ref()
                {
                    cx.stop_propagation();
                    dismiss(window, cx);
                }
            })
            .child(probe)
            .child(content)
            .children(pane)
            .children(outer.into_iter().flatten().flatten());
        gpui_kit::Refineable::refine(root.style(), &self.style);
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transitions_start_and_settle_where_the_states_are() {
        use SplitViewDisplayMode as D;
        let (open, compact) = (320., 48.);
        let now = Instant::now();
        for side in [SplitViewPanePlacement::Left, SplitViewPanePlacement::Right] {
            for display in [D::Overlay, D::Inline, D::CompactOverlay, D::CompactInline] {
                let (closed, opened) = (Mode::of(display, side, false), Mode::of(display, side, true));
                let opening = Transition::between(closed, opened, open, compact, (0., closed.clip(open, compact)), now).unwrap();
                assert_eq!((opening.pane.1, opening.clip.1, opening.content.1), (0., 0., 0.));
                let closing = Transition::between(opened, closed, open, compact, (0., 0.), now).unwrap();
                // a pane that stays visible ends where its closed state puts it
                if closed != Mode::Closed {
                    assert_eq!(closing.clip.1, closed.clip(open, compact), "{display:?} {side:?}");
                }
            }
        }
    }
}
