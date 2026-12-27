//! WinUI's `TeachingTip`: a bubble with a tail, pointing at its target or
//! resting at the window's edge.

use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Bounds, BoxShadow, Corners, ElementId, Entity, FocusHandle, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, PathBuilder, Pixels, Point, RenderOnce, SharedString, Size, StatefulInteractiveElement as _, Styled as _, Window,
    anchored, base, canvas, deferred, point, px,
};
use web_time::Instant;

use crate::Button;
use crate::templates::{CONTROL, Look, Template, styles};
use crate::tokens::keys;
use crate::visual::{Chrome, Ease, VisualState, focus_rect, motion_ms, track_pointer};
use crate::zoom::div;

// TeachingTip.h: the expand and contract animations
const SETTLE_MS: u128 = 700;
const OPEN_MS: u32 = 300;
const OPEN_EASE: Ease = Ease::Bezier([0.1, 0.9, 0.2, 1.]);
const CLOSE_MS: u32 = 200;
const CLOSE_EASE: Ease = Ease::Bezier([0.7, 0., 1., 0.5]);
// TeachingTipTailShortSideLength and TeachingTipTailMargin, grid lengths in the theme resources
const SHORT: f32 = 8.;
const TAIL_MARGIN: f32 = 10.;
// the template's Polygon is 20x10, 2px of it over the bubble
const TAIL_LONG: f32 = 20.;
// TeachingTip.h: MinimumTipEdgeToTailCenter and s_untargetedTipWindowEdgeMargin
const EDGE_TO_TAIL_CENTER: f32 = SHORT + TAIL_MARGIN + TAIL_LONG / 2.;
const WINDOW_MARGIN: f32 = 24.;
// TextBlock's line box for 14px Segoe UI
const LINE: f32 = 19.;
// SymbolIcon's fixed size
const ICON: f32 = 20.;

/// `TeachingTipPlacementMode`: where the tip goes relative to its target (or,
/// without one, in the window).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TeachingTipPlacement {
    #[default]
    Auto,
    Top,
    Bottom,
    Left,
    Right,
    TopRight,
    TopLeft,
    BottomRight,
    BottomLeft,
    LeftTop,
    LeftBottom,
    RightTop,
    RightBottom,
    Center,
}

/// `TeachingTipHeroContentPlacementMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TeachingTipHeroContentPlacement {
    /// Away from the tail.
    #[default]
    Auto,
    Top,
    Bottom,
}

/// `TeachingTipCloseReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TeachingTipCloseReason {
    CloseButton,
    LightDismiss,
    /// There was no room to open it.
    Programmatic,
}

type ClosedHandler = Rc<dyn Fn(TeachingTipCloseReason, &mut Window, &mut App)>;
type ActionHandler = Rc<dyn Fn(&mut Window, &mut App)>;
type HeroBuilder = Box<dyn FnOnce(Corners<Pixels>) -> AnyElement>;

/// A WinUI 3 teaching tip. It renders as its [`TeachingTip::target`] (nothing
/// without one) and shows the tip over the window while [`TeachingTip::open`].
#[derive(IntoElement)]
pub struct TeachingTip {
    id: ElementId,
    open: bool,
    target: Option<AnyElement>,
    title: SharedString,
    subtitle: SharedString,
    icon: Option<SharedString>,
    hero: Option<HeroBuilder>,
    hero_placement: TeachingTipHeroContentPlacement,
    content: Option<AnyElement>,
    action_button: Option<SharedString>,
    close_button: Option<SharedString>,
    placement: TeachingTipPlacement,
    placement_margin: Pixels,
    light_dismiss: bool,
    on_action: Option<ActionHandler>,
    on_closed: Option<ClosedHandler>,
}

impl TeachingTip {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            open: false,
            target: None,
            title: SharedString::default(),
            subtitle: SharedString::default(),
            icon: None,
            hero: None,
            hero_placement: TeachingTipHeroContentPlacement::Auto,
            content: None,
            action_button: None,
            close_button: None,
            placement: TeachingTipPlacement::Auto,
            placement_margin: px(0.),
            light_dismiss: false,
            on_action: None,
            on_closed: None,
        }
    }

    /// `IsOpen`. Set it back to false in [`TeachingTip::on_closed`].
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// The element the tail points at, rendered where the tip is placed.
    pub fn target(mut self, target: impl IntoElement) -> Self {
        self.target = Some(target.into_any_element());
        self
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = title.into();
        self
    }

    pub fn subtitle(mut self, subtitle: impl Into<SharedString>) -> Self {
        self.subtitle = subtitle.into();
        self
    }

    /// `IconSource`: a glyph from the symbol font beside the titles.
    pub fn icon(mut self, glyph: impl Into<SharedString>) -> Self {
        self.icon = Some(glyph.into());
        self
    }

    /// `HeroContent`, edge to edge above or below the rest. It is given the
    /// corner radii to round itself with, as gpui can't clip to them.
    pub fn hero_content<E: IntoElement>(mut self, hero: impl FnOnce(Corners<Pixels>) -> E + 'static) -> Self {
        self.hero = Some(Box::new(move |corners| hero(corners).into_any_element()));
        self
    }

    pub fn hero_content_placement(mut self, placement: TeachingTipHeroContentPlacement) -> Self {
        self.hero_placement = placement;
        self
    }

    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }

    /// `ActionButtonContent`.
    pub fn action_button(mut self, label: impl Into<SharedString>) -> Self {
        self.action_button = Some(label.into());
        self
    }

    /// `CloseButtonContent`: a footer button instead of the header's ✕.
    pub fn close_button(mut self, label: impl Into<SharedString>) -> Self {
        self.close_button = Some(label.into());
        self
    }

    pub fn preferred_placement(mut self, placement: TeachingTipPlacement) -> Self {
        self.placement = placement;
        self
    }

    /// `PlacementMargin`, the same on every side.
    pub fn placement_margin(mut self, margin: Pixels) -> Self {
        self.placement_margin = margin;
        self
    }

    /// A press outside or Escape closes the tip.
    pub fn is_light_dismiss_enabled(mut self, enabled: bool) -> Self {
        self.light_dismiss = enabled;
        self
    }

    /// `ActionButtonClick`.
    pub fn on_action_button_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_action = Some(Rc::new(handler));
        self
    }

    /// Called when the tip is closed from inside, or could not open.
    pub fn on_closed(mut self, handler: impl Fn(TeachingTipCloseReason, &mut Window, &mut App) + 'static) -> Self {
        self.on_closed = Some(Rc::new(handler));
        self
    }
}

struct TipState {
    open: bool,
    // no room: don't ask again until `open` goes false
    rejected: bool,
    opened_at: Option<Instant>,
    closed_at: Option<Instant>,
    target: Bounds<Pixels>,
    // the target and window the tip was positioned against; like WinUI it
    // only moves when the window's size changes
    anchor: Bounds<Pixels>,
    viewport: Size<Pixels>,
    // when the tip opened or the window's size last changed
    moved_at: Option<Instant>,
    placement: Option<TeachingTipPlacement>,
    tip: Size<Pixels>,
    hero_height: Pixels,
    body_height: Pixels,
    content_height: Pixels,
    focus: FocusHandle,
    previous_focus: Option<FocusHandle>,
}

impl TipState {
    /// The target may still be on its way to its place, as panes and pages ease there.
    fn settling(&self) -> bool {
        self.moved_at.is_some_and(|at| at.elapsed().as_millis() < SETTLE_MS)
    }
}

#[derive(Clone, Copy)]
enum Part {
    Tip,
    Hero,
    Body,
    Content,
}

/// The tip mid-animation. gpui can't scale an element, so the bubble, tail and
/// text are laid out at the scaled size; a caller's own elements are cut to it.
#[derive(Clone, Copy)]
struct Zoom {
    x: f32,
    y: f32,
    /// `CenterPoint`, in the full-size tip.
    pivot: Point<Pixels>,
    tip: Size<Pixels>,
    hero_height: Pixels,
    content_height: Pixels,
}

impl Zoom {
    fn new(progress: f32, opening: bool, placement: P, s: &TipState) -> Self {
        let (w, h) = (s.tip.width.as_f32(), s.tip.height.as_f32());
        let (x, y) = if opening { ((20. / w).min(0.01), (20. / h).min(0.01)) } else { (20. / w, 20. / h) };
        // progress runs from the small end to full size
        let at = |small: f32| small + (1. - small) * progress;
        Self {
            x: at(x),
            y: at(y),
            pivot: zoom_center(placement, s.tip),
            tip: s.tip,
            hero_height: s.hero_height,
            content_height: s.content_height,
        }
    }

    fn at(&self, p: Point<Pixels>) -> Point<Pixels> {
        point(self.pivot.x + (p.x - self.pivot.x) * self.x, self.pivot.y + (p.y - self.pivot.y) * self.y)
    }

    fn text(&self) -> f32 {
        self.x.min(self.y)
    }
}

/// DefaultButtonStyle's 32px button at `k` of its size.
fn scaled_button(button: Button, k: f32) -> Button {
    button
        .h(px(32. * k))
        .px(px(12. * k))
        .py(px(0.))
        .rounded(px(4. * k))
        .text_size(px(14. * k))
        .line_height(px(LINE * k))
        .whitespace_nowrap()
}

/// `UpdateDynamicBindings`' CenterPoint: where the tail meets the bubble, or the
/// middle of a tip without one.
fn zoom_center(placement: P, tip: Size<Pixels>) -> Point<Pixels> {
    let (w, h) = (tip.width, tip.height);
    let short = px(SHORT);
    let near = px(SHORT + TAIL_MARGIN + 1.);
    match placement {
        P::Auto => point(w / 2., h / 2.),
        P::Top | P::Center => point(w / 2., h - short),
        P::Bottom => point(w / 2., short),
        P::Left => point(w - short, h / 2.),
        P::Right => point(short, h / 2.),
        P::TopRight => point(near, h - short),
        P::TopLeft => point(w - near, h - short),
        P::BottomRight => point(near, short),
        P::BottomLeft => point(w - near, short),
        P::LeftTop => point(w - short, h - near),
        P::LeftBottom => point(w - short, near),
        P::RightTop => point(short, h - near),
        P::RightBottom => point(short, near),
    }
}

fn measure(state: &Entity<TipState>, part: Part) -> impl IntoElement + use<> {
    let state = state.clone();
    canvas(
        move |bounds: Bounds<Pixels>, window, cx| {
            let s = state.read(cx);
            let changed = match part {
                Part::Tip => s.tip != bounds.size,
                Part::Hero => s.hero_height != bounds.size.height,
                Part::Body => s.body_height != bounds.size.height,
                Part::Content => s.content_height != bounds.size.height,
            };
            if changed {
                state.update(cx, |s, _| match part {
                    Part::Tip => s.tip = bounds.size,
                    Part::Hero => s.hero_height = bounds.size.height,
                    Part::Body => s.body_height = bounds.size.height,
                    Part::Content => s.content_height = bounds.size.height,
                });
                window.request_animation_frame();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

use TeachingTipPlacement as P;

fn fallback_order(preferred: P) -> [P; 13] {
    let mut list = [
        P::Top,
        P::Bottom,
        P::Left,
        P::Right,
        P::TopLeft,
        P::TopRight,
        P::BottomLeft,
        P::BottomRight,
        P::LeftTop,
        P::LeftBottom,
        P::RightTop,
        P::RightBottom,
        P::Center,
    ];
    let swaps: &[(usize, usize)] = match preferred {
        P::Bottom | P::BottomLeft | P::BottomRight => &[(0, 1), (4, 6), (5, 7)],
        P::Left | P::LeftTop | P::LeftBottom => &[(0, 2), (1, 3), (4, 8), (5, 9), (6, 10), (7, 11)],
        P::Right | P::RightTop | P::RightBottom => &[(0, 2), (1, 3), (4, 8), (5, 9), (6, 10), (7, 11), (0, 1), (4, 6), (5, 7)],
        _ => &[],
    };
    for &(a, b) in swaps {
        list.swap(a, b);
    }
    if let Some(at) = list.iter().position(|&p| p == preferred) {
        list[..=at].rotate_right(1);
    }
    list
}

/// `DetermineEffectivePlacementTargeted`: the first placement in the fallback
/// order with room around the target, or none.
fn targeted_placement(
    target: Bounds<Pixels>,
    tip: Size<Pixels>,
    window: Size<Pixels>,
    preferred: P,
    // whether there is hero content, whether it is too tall for a side tail, and its placement
    hero: Option<(bool, TeachingTipHeroContentPlacement)>,
) -> Option<P> {
    let (x, y) = (target.origin.x.as_f32(), target.origin.y.as_f32());
    let (tw, th) = (target.size.width.as_f32(), target.size.height.as_f32());
    let (w, h) = (tip.width.as_f32(), tip.height.as_f32());
    let (left, top) = (x, y);
    let (right, bottom) = (window.width.as_f32() - (x + tw), window.height.as_f32() - (y + th));
    let (mx, my) = (tw / 2., th / 2.);
    let (tip_w, tip_h) = (w + SHORT, h + SHORT);

    let fits = |p: P| {
        if let Some((tall, placement)) = hero {
            if tall && matches!(p, P::Left | P::Right) {
                return false;
            }
            match placement {
                TeachingTipHeroContentPlacement::Bottom => {
                    if matches!(p, P::Top | P::TopRight | P::TopLeft | P::RightTop | P::LeftTop | P::Center) {
                        return false;
                    }
                }
                TeachingTipHeroContentPlacement::Top => {
                    if matches!(p, P::Bottom | P::BottomLeft | P::BottomRight | P::RightBottom | P::LeftBottom) {
                        return false;
                    }
                }
                TeachingTipHeroContentPlacement::Auto => {}
            }
        }
        let is_left = matches!(p, P::Left | P::LeftTop | P::LeftBottom);
        let is_right = matches!(p, P::Right | P::RightTop | P::RightBottom);
        let is_top = matches!(p, P::Top | P::TopLeft | P::TopRight);
        let is_bottom = matches!(p, P::Bottom | P::BottomLeft | P::BottomRight);
        // the target's edge, or its midpoint, is out of the window
        if (is_left && left < 0.) || (is_right && right < 0.) || (is_top && top < 0.) || (is_bottom && bottom < 0.) {
            return false;
        }
        if (left < -mx || right < -mx) && (is_top || is_bottom || p == P::Center) {
            return false;
        }
        if (top < -my || bottom < -my) && (is_left || is_right || p == P::Center) {
            return false;
        }
        if (is_top && tip_h > top) || (is_bottom && tip_h > bottom) || (is_left && tip_w > left) || (is_right && tip_w > right) {
            return false;
        }
        let narrow = w / 2. > left + mx || w / 2. > right + mx;
        let short = h / 2. > top + my || h / 2. > bottom + my;
        match p {
            P::Top => !narrow,
            P::Bottom => !narrow,
            P::Center => !narrow && tip_h <= top + my,
            P::Left | P::Right => !short,
            P::TopLeft | P::BottomLeft => w - EDGE_TO_TAIL_CENTER <= left + mx,
            P::TopRight | P::BottomRight => w - EDGE_TO_TAIL_CENTER <= right + mx,
            P::LeftTop | P::RightTop => h - EDGE_TO_TAIL_CENTER <= top + my,
            P::LeftBottom | P::RightBottom => h - EDGE_TO_TAIL_CENTER <= bottom + my,
            P::Auto => false,
        }
    };
    fallback_order(preferred).into_iter().find(|&p| fits(p))
}

fn targeted_origin(placement: P, target: Bounds<Pixels>, tip: Size<Pixels>, margin: Pixels) -> Point<Pixels> {
    let center = target.center();
    let inset = px(EDGE_TO_TAIL_CENTER);
    let (w, h) = (tip.width, tip.height);
    let x = match placement {
        P::Top | P::Bottom | P::Center | P::Auto => center.x - w / 2.,
        P::TopRight | P::BottomRight => center.x - inset,
        P::TopLeft | P::BottomLeft => center.x - w + inset,
        P::Left | P::LeftTop | P::LeftBottom => target.left() - w - margin,
        P::Right | P::RightTop | P::RightBottom => target.right() + margin,
    };
    let y = match placement {
        P::Top | P::TopRight | P::TopLeft | P::Auto => target.top() - h - margin,
        P::Bottom | P::BottomRight | P::BottomLeft => target.bottom() + margin,
        P::Left | P::Right => center.y - h / 2.,
        P::LeftTop | P::RightTop => center.y - h + inset,
        P::LeftBottom | P::RightBottom => center.y - inset,
        P::Center => center.y - h - margin,
    };
    point(x, y)
}

fn untargeted_origin(preferred: P, tip: Size<Pixels>, window: Size<Pixels>, margin: Pixels) -> Point<Pixels> {
    let edge = px(WINDOW_MARGIN) + margin;
    let near = edge;
    let (far_x, far_y) = (window.width - tip.width - edge, window.height - tip.height - edge);
    let (mid_x, mid_y) = ((window.width - tip.width) / 2., (window.height - tip.height) / 2.);
    let x = match preferred {
        P::Auto | P::Top | P::Bottom | P::Center => mid_x,
        P::Left | P::TopLeft | P::BottomLeft | P::LeftTop | P::LeftBottom => near,
        P::Right | P::TopRight | P::BottomRight | P::RightTop | P::RightBottom => far_x,
    };
    let y = match preferred {
        P::Left | P::Right | P::Center => mid_y,
        P::Top | P::TopLeft | P::TopRight | P::LeftTop | P::RightTop => near,
        P::Auto | P::Bottom | P::BottomLeft | P::BottomRight | P::LeftBottom | P::RightBottom => far_y,
    };
    point(x, y)
}

/// The tail over the whole tip grid: it covers the bubble's border along its
/// base and carries the border on around its two slopes.
fn tail(placement: P, fill: Hsla, stroke: Hsla, zoom: Option<Zoom>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let (w, h) = (bounds.size.width.as_f32(), bounds.size.height.as_f32());
            let inset = EDGE_TO_TAIL_CENTER;
            // the base's centre on the bubble's edge, and the way the tip points
            let (at, out) = match placement {
                P::Top | P::Center => ((w / 2., h - SHORT), (0., 1.)),
                P::TopRight => ((inset, h - SHORT), (0., 1.)),
                P::TopLeft => ((w - inset, h - SHORT), (0., 1.)),
                P::Bottom => ((w / 2., SHORT), (0., -1.)),
                P::BottomRight => ((inset, SHORT), (0., -1.)),
                P::BottomLeft => ((w - inset, SHORT), (0., -1.)),
                P::Left => ((w - SHORT, h / 2.), (1., 0.)),
                P::LeftTop => ((w - SHORT, h - inset), (1., 0.)),
                P::LeftBottom => ((w - SHORT, inset), (1., 0.)),
                P::Right => ((SHORT, h / 2.), (-1., 0.)),
                P::RightTop => ((SHORT, h - inset), (-1., 0.)),
                P::RightBottom => ((SHORT, inset), (-1., 0.)),
                P::Auto => return,
            };
            let (ox, oy): (f32, f32) = out;
            // `along` the edge, `beyond` it
            let p = |along: f32, beyond: f32| {
                let p = point(px(at.0 + ox * beyond + oy.abs() * along), px(at.1 + oy * beyond + ox.abs() * along));
                bounds.origin + zoom.map_or(p, |z| z.at(p))
            };
            let (a, apex, b) = (p(-8.5, -1.), p(0., SHORT - 0.5), p(8.5, -1.));
            let mut path = PathBuilder::fill();
            path.move_to(a);
            path.line_to(apex);
            path.line_to(b);
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, fill);
            }
            let mut path = PathBuilder::stroke(px(1.));
            path.move_to(a);
            path.line_to(apex);
            path.line_to(b);
            if let Ok(path) = path.build() {
                window.paint_path(path, stroke);
            }
        },
    )
    .absolute()
    .inset_0()
}

/// The header's ✕ (`AlternateCloseButtonStyle`).
fn alternate_close(
    id: ElementId,
    scale: f32,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let visual = VisualState::of(&id, window, cx);
    let state = visual.read(cx).common(false).name();
    let template = Template::get(styles::ALTERNATE_CLOSE_BUTTON_STYLE).expect("teaching tip close button template");
    let look = Look::new(template, &[state], None, cx);
    let size = look.theme.number(keys::TEACHING_TIP_ALTERNATE_CLOSE_BUTTON_SIZE) * scale;
    let glyph = look.theme.number(keys::TEACHING_TIP_ALTERNATE_CLOSE_BUTTON_GLYPH_SIZE) * scale;
    let symbol = look.theme.symbol_font();
    let foreground = look.color("ContentPresenter", "Foreground");
    let chrome = Chrome {
        fill: look.color("ContentPresenter", "Background"),
        stroke: look.stroke("ContentPresenter", "BorderBrush"),
        widths: look.edges("ContentPresenter", "BorderThickness"),
        radius: look.theme.radius(keys::CONTROL_CORNER_RADIUS),
        inner_fill: true,
    };
    let padding = look.px(CONTROL, "Padding") * scale;
    let radius = chrome.radius;
    let focused = window.use_keyed_state(ElementId::NamedChild(Arc::new(id.clone()), "winui-focus".into()), cx, |_, cx| {
        cx.focus_handle()
    });
    let focus = focused.read(cx).clone();
    let ring = (focus.is_focused(window) && window.last_input_was_keyboard()).then(|| focus_rect([px(3.) - padding; 4], radius, cx));
    let button = base::Button::new(id)
        .accessibility_label("Close")
        .track_focus(&focus.tab_stop(true))
        .on_click(move |_, window, cx| on_click(window, cx))
        .size(px(size))
        .p(padding)
        .child(
            div()
                .relative()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .children(chrome.layers())
                .child(
                    div()
                        .relative()
                        .font_family(symbol)
                        .text_size(px(glyph))
                        .line_height(px(glyph))
                        .text_color(foreground)
                        .child("\u{e711}"),
                )
                .children(ring),
        );
    track_pointer(button, &visual).tooltip(crate::tool_tip("Close")).into_any_element()
}

fn child_id(id: &ElementId, name: &'static str) -> ElementId {
    ElementId::NamedChild(Arc::new(id.clone()), name.into())
}

impl RenderOnce for TeachingTip {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(child_id(&self.id, "winui-teaching-tip"), cx, |_, cx| TipState {
            open: false,
            rejected: false,
            opened_at: None,
            closed_at: None,
            target: Bounds::default(),
            anchor: Bounds::default(),
            viewport: Size::default(),
            moved_at: None,
            placement: None,
            tip: Size::default(),
            hero_height: px(0.),
            body_height: px(0.),
            content_height: px(0.),
            focus: cx.focus_handle(),
            previous_focus: None,
        });
        let target = self.target.take().map(|target| {
            let state = state.clone();
            let measure = canvas(
                move |bounds, window, cx| {
                    let s = state.read(cx);
                    let viewport = window.viewport_size();
                    if s.target != bounds || (s.open && (s.settling() || s.viewport != viewport)) {
                        state.update(cx, |s, _| {
                            s.target = bounds;
                            if s.open && s.viewport != viewport {
                                s.viewport = viewport;
                                s.moved_at = Some(Instant::now());
                            }
                            if s.open && s.settling() {
                                s.anchor = bounds;
                                window.request_animation_frame();
                            }
                        });
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0();
            // the outer row keeps the measured box the target's own width
            div().flex().child(div().relative().child(target).child(measure))
        });
        let targeted = target.is_some();
        let popup = self.popup(&state, targeted, window, cx);
        match target {
            Some(target) => target.children(popup),
            None => div().children(popup),
        }
    }
}

impl TeachingTip {
    fn popup(self, state: &Entity<TipState>, targeted: bool, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        let now = Instant::now();
        let viewport = window.viewport_size();
        let open = self.open;
        let focused = window.focused(cx);
        // opening and closing
        let restore = state.update(cx, |s, _| {
            if !open {
                s.rejected = false;
            }
            if open && !s.open && !s.rejected {
                s.open = true;
                s.opened_at = None;
                s.closed_at = None;
                s.placement = None;
                s.tip = Size::default();
                s.anchor = s.target;
                s.viewport = viewport;
                s.moved_at = Some(now);
                s.previous_focus = focused.clone();
            } else if !open && s.open {
                s.open = false;
                s.closed_at = s.opened_at.is_some().then_some(now);
                return s.previous_focus.take().map(|previous| (s.focus.clone(), previous));
            }
            None
        });
        if let Some((focus, previous)) = restore
            && focus.contains_focused(window, cx)
        {
            previous.focus(window, cx);
        }

        let close_ms = motion_ms(CLOSE_MS, cx);
        let s = state.read(cx);
        let (is_open, tip, focus) = (s.open, s.tip, s.focus.clone());
        let closing = match s.closed_at {
            Some(at) if !is_open && close_ms > 0 => Some(now.saturating_duration_since(at).as_secs_f32() * 1000. / close_ms as f32),
            _ => None,
        };
        if !is_open && closing.is_none_or(|t| t >= 1.) {
            return None;
        }

        // place it once its size is known
        let mut placement = s.placement;
        if (placement.is_none() || (s.settling() && is_open)) && tip.width > px(0.) && !(targeted && s.target == Bounds::default()) {
            let hero = self
                .hero
                .is_some()
                .then(|| (s.hero_height > s.body_height - px(TAIL_LONG), self.hero_placement));
            placement = if targeted {
                targeted_placement(s.anchor, tip, viewport, self.placement, hero)
            } else {
                (viewport.width > tip.width && viewport.height > tip.height).then_some(P::Auto)
            };
            // a tip already on screen stays there when its window gets too small
            placement = placement.or(s.placement);
            let first = s.placement.is_none();
            let fits = placement.is_some();
            state.update(cx, |s, _| {
                if fits {
                    s.placement = placement;
                    s.opened_at.get_or_insert(now);
                } else {
                    s.open = false;
                    s.rejected = true;
                }
            });
            if !fits {
                if let Some(on_closed) = self.on_closed {
                    window.defer(cx, move |window, cx| on_closed(TeachingTipCloseReason::Programmatic, window, cx));
                }
                return None;
            }
            if self.light_dismiss && first {
                // the first button takes the focus, once it has been drawn
                let focus = focus.clone();
                window.defer(cx, move |window, cx| {
                    focus.focus(window, cx);
                    window.on_next_frame(|window, cx| window.focus_next(cx));
                });
            }
        }
        let s = state.read(cx);
        let tail_placement = placement.filter(|_| targeted).unwrap_or(P::Auto);
        let origin = match placement {
            Some(p) if targeted => targeted_origin(p, s.anchor, tip, self.placement_margin),
            Some(_) => untargeted_origin(self.placement, tip, viewport, self.placement_margin),
            None => Point::default(),
        };
        let grown = match (closing, s.opened_at) {
            (Some(t), _) => 1. - CLOSE_EASE.apply(t),
            (None, Some(at)) => {
                let ms = motion_ms(OPEN_MS, cx);
                let t = if ms == 0 {
                    1.
                } else {
                    (now.saturating_duration_since(at).as_secs_f32() * 1000. / ms as f32).min(1.)
                };
                if t < 1. {
                    window.request_animation_frame();
                }
                OPEN_EASE.apply(t)
            }
            (None, None) => 0.,
        };
        if closing.is_some() || placement.is_none() {
            window.request_animation_frame();
        }

        let zoom = (grown < 1. && placement.is_some()).then(|| Zoom::new(grown, closing.is_none(), tail_placement, state.read(cx)));
        let bubble = self.bubble(state, tail_placement, zoom, window, cx);
        let (light_dismiss, on_closed, closable) = (bubble.light_dismiss, bubble.on_closed, is_open && placement.is_some());
        let dismiss = on_closed.clone();
        if light_dismiss && closable {
            let on_closed = on_closed.clone();
            let owner = ElementId::from(("winui-teaching-tip", state.entity_id()));
            crate::visual::on_deactivate(&owner, window, cx, move |window, cx| {
                if let Some(on_closed) = on_closed.as_ref() {
                    on_closed(TeachingTipCloseReason::LightDismiss, window, cx);
                }
            });
        }
        let escape = on_closed;
        let tip = div()
            .id("winui-teaching-tip")
            // unseen until it has been measured and placed
            .opacity(if placement.is_some() { 1. } else { 0. })
            .track_focus(&focus)
            .occlude()
            .on_key_down(move |e, window, cx| {
                if light_dismiss && e.keystroke.key == "escape" {
                    cx.stop_propagation();
                    if let Some(on_closed) = escape.as_ref() {
                        on_closed(TeachingTipCloseReason::LightDismiss, window, cx);
                    }
                }
            })
            .child(bubble.element);
        // the light-dismiss layer takes the press, as WinUI's indicator popup does
        let layer = (light_dismiss && closable).then(|| {
            let layer = div()
                .id("winui-teaching-tip-dismiss")
                .w(viewport.width)
                .h(viewport.height)
                .occlude()
                .on_any_mouse_down(move |_, window, cx| {
                    cx.stop_propagation();
                    if let Some(on_closed) = dismiss.as_ref() {
                        on_closed(TeachingTipCloseReason::LightDismiss, window, cx);
                    }
                });
            deferred(anchored().position(Point::default()).child(layer)).with_priority(crate::visual::POPUP)
        });
        let popup = deferred(anchored().position(origin).child(tip)).with_priority(crate::visual::POPUP);
        Some(div().children(layer).child(popup).into_any_element())
    }

    fn bubble(self, state: &Entity<TipState>, placement: P, zoom: Option<Zoom>, window: &mut Window, cx: &mut App) -> Bubble {
        let light_dismiss = self.light_dismiss;
        let template = Template::get(styles::DEFAULT_TEACHING_TIP_STYLE).expect("teaching tip template");
        let look = Look::new(template, &[if light_dismiss { "LightDismiss" } else { "NormalDismiss" }], None, cx);
        let t = &look.theme;
        let background = look.color("ContentRootGrid", "Background");
        let border = look.color("ContentRootGrid", "BorderBrush");
        let title_color = t.color(keys::TEACHING_TIP_TITLE_FOREGROUND_BRUSH);
        let subtitle_color = t.color(keys::TEACHING_TIP_SUBTITLE_FOREGROUND_BRUSH);
        let foreground = t.color(keys::TEACHING_TIP_FOREGROUND_BRUSH);
        let font = t.font_family.clone();
        let symbol = t.symbol_font();
        let k = zoom.map_or(1., |z| z.text());
        let scaled = |edges: [Pixels; 4]| edges.map(|e| e * k);
        let radius = t.radius(keys::OVERLAY_CORNER_RADIUS) * k;
        let [bl, bt, br, bb] = t.edges(keys::TEACHING_TIP_CONTENT_BORDER_THICKNESS_UNTARGETED);
        let [ml, mt, mr, mb] = scaled(t.edges(keys::TEACHING_TIP_CONTENT_MARGIN));
        let max_width = px(t.number(keys::TEACHING_TIP_MAX_WIDTH));
        let min_height = px(t.number(keys::TEACHING_TIP_MIN_HEIGHT));
        let max_height = px(t.number(keys::TEACHING_TIP_MAX_HEIGHT));
        let icon_margin = scaled(t.edges(keys::TEACHING_TIP_ICON_PRESENTER_MARGIN_WITH_ICON));
        let header_margin = scaled(t.edges(keys::TEACHING_TIP_TITLE_STACK_PANEL_MARGIN_WITH_HEADER_CLOSE_BUTTON));
        let panel_margin = scaled(t.edges(keys::TEACHING_TIP_BUTTON_PANEL_MARGIN));
        let left_margin = scaled(t.edges(keys::TEACHING_TIP_LEFT_BUTTON_MARGIN));
        let right_margin = scaled(t.edges(keys::TEACHING_TIP_RIGHT_BUTTON_MARGIN));
        let dark = t.is_dark();

        // UpdateButtonsState
        let header_close = self.close_button.is_none() && !light_dismiss;

        let on_closed = self.on_closed;
        let close = |reason| {
            let on_closed = on_closed.clone();
            move |window: &mut Window, cx: &mut App| {
                if let Some(on_closed) = on_closed.as_ref() {
                    on_closed(reason, window, cx);
                }
            }
        };

        let icon = self.icon.map(|glyph| {
            let [l, t, r, b] = icon_margin;
            div().flex_none().flex().items_center().pl(l).pt(t).pr(r).pb(b).child(
                div()
                    .font_family(symbol)
                    .text_size(px(ICON * k))
                    .line_height(px(ICON * k))
                    .text_color(foreground)
                    .child(glyph),
            )
        });
        let text = |text: SharedString, color| (!text.is_empty()).then(|| div().text_color(color).child(text));
        let titles = div()
            .flex_auto()
            .min_w_0()
            .when(header_close, |d| d.pr(header_margin[2]))
            // rounding at a scaled size mustn't wrap what fits at full size
            .when_some(zoom, |d, z| if z.tip.width < max_width { d.whitespace_nowrap() } else { d.mr(px(-2.)) })
            .children(text(self.title, title_color).map(|d| d.font_weight(FontWeight::SEMIBOLD)))
            .children(text(self.subtitle, subtitle_color));

        let buttons = (self.action_button.is_some() || self.close_button.is_some()).then(|| {
            let both = self.action_button.is_some() && self.close_button.is_some();
            let slot = |margin: [Pixels; 4], button: Button| {
                let [l, t, r, b] = margin;
                let button = match zoom {
                    Some(_) => scaled_button(button, k),
                    None => button,
                };
                div().flex_auto().min_w_0().pl(l).pt(t).pr(r).pb(b).child(button.w_full())
            };
            let action = self.action_button.map(|label| {
                let on_action = self.on_action;
                let button = Button::new(child_id(&self.id, "action"))
                    .label(label)
                    .on_click(move |_, window, cx| {
                        if let Some(on_action) = on_action.as_ref() {
                            on_action(window, cx);
                        }
                    });
                slot(if both { left_margin } else { panel_margin }, button)
            });
            let closer = self.close_button.map(|label| {
                let close = close(TeachingTipCloseReason::CloseButton);
                let button = Button::new(child_id(&self.id, "close"))
                    .label(label)
                    .on_click(move |_, window, cx| close(window, cx));
                slot(if both { right_margin } else { panel_margin }, button)
            });
            div().flex().children(action).children(closer)
        });

        let body_content = div()
            .pl(ml)
            .pt(mt)
            .pr(mr)
            .pb(mb)
            .child(div().flex().children(icon).child(titles))
            // no TeachingTipMainContentPresentMargin: WinUI misses that state for content
            // set before its template is applied, as all of the gallery's is
            .children(self.content.map(|content| match zoom {
                Some(z) => div().flex_none().h(z.content_height * k).child(content),
                None => div().relative().child(content).child(measure(state, Part::Content)),
            }))
            .children(buttons);
        let alternate = header_close.then(|| {
            let button = alternate_close(
                child_id(&self.id, "alternate-close"),
                k,
                close(TeachingTipCloseReason::CloseButton),
                window,
                cx,
            );
            div().absolute().top_0().right_0().child(button)
        });
        let body = div()
            .relative()
            .flex()
            .flex_col()
            .min_h_0()
            .child(
                div()
                    .id("winui-teaching-tip-scroll")
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(body_content),
            )
            .when(zoom.is_none(), |d| d.child(measure(state, Part::Body)))
            .children(alternate);

        // HeroContentTop/Bottom: Auto keeps the hero away from the tail
        let hero_below = match self.hero_placement {
            TeachingTipHeroContentPlacement::Top => false,
            TeachingTipHeroContentPlacement::Bottom => true,
            TeachingTipHeroContentPlacement::Auto => {
                matches!(
                    placement,
                    P::Bottom | P::BottomLeft | P::BottomRight | P::LeftBottom | P::RightBottom
                )
            }
        };
        let hero = self.hero.map(|hero| {
            let inner = (radius - bt).max(px(0.));
            let (top, bottom) = if hero_below { (px(0.), inner) } else { (inner, px(0.)) };
            let corners = Corners {
                top_left: top,
                top_right: top,
                bottom_right: bottom,
                bottom_left: bottom,
            };
            div()
                .relative()
                .flex_none()
                .overflow_hidden()
                .map(|d| match zoom {
                    // the middle of it shows
                    Some(z) => {
                        let (w, h) = (z.tip.width - px(SHORT * 2.), z.hero_height);
                        let at = point(-w * ((1. - z.x) / 2.), -h * ((1. - z.y) / 2.));
                        d.h(h * z.y).child(div().absolute().left(at.x).top(at.y).child(hero(corners)))
                    }
                    None => d.child(hero(corners)).child(measure(state, Part::Hero)),
                })
        });
        let (above, below) = if hero_below { (None, hero) } else { (hero, None) };

        let short = px(SHORT);
        let shadow = vec![BoxShadow {
            color: Hsla {
                h: 0.,
                s: 0.,
                l: 0.,
                a: if dark { 0.26 } else { 0.14 },
            },
            offset: point(px(0.), px(8.) * k),
            blur_radius: px(16.) * k,
            spread_radius: px(0.),
            inset: false,
        }];
        let root = div()
            .flex()
            .flex_col()
            // TeachingTipMinWidth doesn't widen the bubble in WinUI: it fits its content
            .max_w(max_width - short * 2.)
            .min_h(min_height - short * 2.)
            .max_h(max_height - short * 2.)
            .when_some(zoom, |d, z| {
                let from = z.at(point(short, short));
                let to = z.at(point(z.tip.width - short, z.tip.height - short));
                d.absolute().left(from.x).top(from.y).w(to.x - from.x).h(to.y - from.y).min_h_0().overflow_hidden()
            })
            .rounded(radius)
            .bg(background)
            .border_color(border.opacity(k))
            .border_l(bl)
            .border_t(bt)
            .border_r(br)
            .border_b(bb)
            .shadow(shadow)
            .children(above)
            .child(body)
            .children(below);
        let element = div()
            .relative()
            .map(|d| match zoom {
                Some(z) => d.w(z.tip.width).h(z.tip.height),
                None => d.p(short).child(measure(state, Part::Tip)),
            })
            .font_family(font)
            .text_size(px(14. * k))
            .line_height(px(LINE * k))
            .text_color(foreground)
            .child(root)
            .child(tail(placement, background, border.opacity(k), zoom))
            .into_any_element();
        Bubble {
            element,
            light_dismiss,
            on_closed,
        }
    }
}

struct Bubble {
    element: AnyElement,
    light_dismiss: bool,
    on_closed: Option<ClosedHandler>,
}

#[cfg(test)]
mod tests {
    use gpui_kit::size;

    use super::*;

    #[test]
    fn preferred_placement_leads_its_side_of_the_fallback_order() {
        assert_eq!(fallback_order(P::Auto)[..2], [P::Top, P::Bottom]);
        assert_eq!(fallback_order(P::Bottom)[..3], [P::Bottom, P::Top, P::Left]);
        assert_eq!(fallback_order(P::RightTop)[..3], [P::RightTop, P::Right, P::Left]);
    }

    #[test]
    fn a_zoom_grows_from_the_tails_base() {
        let tip = size(px(320.), px(100.));
        let zoom = Zoom { x: 0.5, y: 0.5, pivot: zoom_center(P::Top, tip), tip, hero_height: px(0.), content_height: px(0.) };
        assert_eq!(zoom.at(point(px(160.), px(92.))), point(px(160.), px(92.)));
        assert_eq!(zoom.at(point(px(0.), px(0.))), point(px(80.), px(46.)));
        assert_eq!(zoom_center(P::Auto, tip), point(px(160.), px(50.)));
        assert_eq!(zoom_center(P::BottomLeft, tip), point(px(301.), px(8.)));
    }

    #[test]
    fn a_tip_without_room_above_goes_below_and_one_without_any_room_stays_shut() {
        let target = Bounds::new(point(px(400.), px(20.)), size(px(120.), px(32.)));
        let cramped = Bounds::new(point(px(100.), px(20.)), size(px(120.), px(32.)));
        let tip = size(px(320.), px(80.));
        assert_eq!(
            targeted_placement(target, tip, size(px(1000.), px(700.)), P::Auto, None),
            Some(P::Bottom)
        );
        assert_eq!(targeted_placement(cramped, tip, size(px(300.), px(100.)), P::Auto, None), None);
    }
}
