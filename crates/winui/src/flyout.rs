use std::sync::Arc;
use web_time::Instant;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Bounds, BoxShadow, ElementId, Entity, FocusHandle, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Point, Styled as _, Window, anchored, canvas, deferred, point, px,
};

use crate::ActiveWinUiTheme as _;
use crate::menu_flyout::{self, MenuFlyout, MenuState};
use crate::templates::{CONTROL, Look, Template, styles};
use crate::tokens::keys;
use crate::visual::{Ease, POPUP, motion_ms, on_deactivate};
use crate::zoom::{Div, div};

// MenuPopupThemeTransition (dxaml LayoutTransition_partial.cpp): the menu
// slides in from half its height inside its final clip, and fades to close
const OPEN_MS: u32 = 250;
const OPEN_EASE: Ease = Ease::Bezier([0., 0., 0., 1.]);
const CLOSED_RATIO: f32 = 0.5;
// the same for submenus (MenuFlyoutSubItem, SplitMenuFlyoutItem)
const SUB_CLOSED_RATIO: f32 = 0.67;
const CLOSE_MS: u32 = 83;
// PopupThemeTransition's timing lives in the OS; measured from WinUI Gallery: a 4px drop while fading in
const PANEL_OFFSET: f32 = 4.;
const PANEL_FADE_MS: u32 = 83;
// FlyoutBase::FlyoutMargin: from the placement target and the window's edges
pub(crate) const MARGIN: f32 = 4.;
pub(crate) const LINE: f32 = 19.;

type PanelContent = Box<dyn FnOnce(FlyoutHandle, &mut Window, &mut App) -> AnyElement>;

/// A WinUI 3 flyout holding any content (`Flyout` with a `FlyoutPresenter`).
/// The content is built when it opens, and gets a [`FlyoutHandle`] to close it.
pub struct Flyout {
    content: PanelContent,
    placement: Option<FlyoutPlacement>,
    // a FlyoutPresenterStyle's Padding, as NavigationView's children flyout sets it
    padding: Option<[Pixels; 4]>,
}

/// `FlyoutBase.Placement`: the side of its target a flyout opens on, centred
/// along it or lined up with its left edge. It takes the other side when
/// there's no room.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum FlyoutPlacement {
    #[default]
    Top,
    Bottom,
    TopEdgeAlignedLeft,
    BottomEdgeAlignedLeft,
}

impl Flyout {
    pub fn new<E: IntoElement>(content: impl FnOnce(FlyoutHandle, &mut Window, &mut App) -> E + 'static) -> Self {
        Self {
            content: Box::new(move |handle, window, cx| content(handle, window, cx).into_any_element()),
            placement: None,
            padding: None,
        }
    }

    pub fn placement(mut self, placement: FlyoutPlacement) -> Self {
        self.placement = Some(placement);
        self
    }

    pub(crate) fn padding(mut self, padding: [Pixels; 4]) -> Self {
        self.padding = Some(padding);
        self
    }
}

/// Closes the flyout it was given by (WinUI's `Flyout.Hide()`).
#[derive(Clone)]
pub struct FlyoutHandle(Entity<FlyoutState>);

impl FlyoutHandle {
    pub fn hide(&self, cx: &mut App) {
        close(&self.0, cx);
    }
}

/// Either kind of flyout, for controls that accept both.
pub enum AnyFlyout {
    Menu(MenuFlyout),
    Panel(Flyout),
}

impl AnyFlyout {
    /// The placement a control gives a flyout that sets none, as
    /// `SplitButton::OpenFlyout` does.
    pub(crate) fn or_placement(mut self, placement: FlyoutPlacement) -> Self {
        match &mut self {
            Self::Menu(menu) => menu.placement.get_or_insert(placement),
            Self::Panel(panel) => panel.placement.get_or_insert(placement),
        };
        self
    }
}

impl From<MenuFlyout> for AnyFlyout {
    fn from(menu: MenuFlyout) -> Self {
        Self::Menu(menu)
    }
}

impl From<Flyout> for AnyFlyout {
    fn from(flyout: Flyout) -> Self {
        Self::Panel(flyout)
    }
}

pub(crate) struct FlyoutState {
    open: bool,
    opened_at: Instant,
    closed_at: Option<Instant>,
    height: f32,
    width: f32,
    trigger: Bounds<Pixels>,
    at: Option<Point<Pixels>>,
    // FlyoutShowOptions.ExclusionRect's top: a menu without room below `at` opens above this
    exclude_top: Option<Pixels>,
    focus: FocusHandle,
    pub(crate) menu: MenuState,
}

impl FlyoutState {
    fn close(&mut self) {
        if self.open {
            self.open = false;
            self.closed_at = Some(Instant::now());
        }
    }
}

pub(crate) fn state(owner: &ElementId, window: &mut Window, cx: &mut App) -> Entity<FlyoutState> {
    let key = ElementId::NamedChild(Arc::new(owner.clone()), "winui-flyout".into());
    window.use_keyed_state(key, cx, |_, cx| FlyoutState {
        open: false,
        opened_at: Instant::now(),
        closed_at: None,
        height: 0.,
        width: 0.,
        trigger: Bounds::default(),
        at: None,
        exclude_top: None,
        focus: cx.focus_handle(),
        menu: MenuState::default(),
    })
}

pub(crate) fn is_open(state: &Entity<FlyoutState>, cx: &App) -> bool {
    state.read(cx).open
}

pub(crate) fn close(state: &Entity<FlyoutState>, cx: &mut App) {
    state.update(cx, |s, cx| {
        s.close();
        cx.notify();
    });
}

pub(crate) fn toggle(state: &Entity<FlyoutState>, window: &mut Window, cx: &mut App) {
    let touch = window.last_input_was_touch();
    let focus = state.update(cx, |s, cx| {
        if s.open {
            s.close();
        } else {
            s.open = true;
            s.at = None;
            s.exclude_top = None;
            s.opened_at = Instant::now();
            s.closed_at = None;
            s.menu = MenuState::new(touch);
        }
        cx.notify();
        s.open.then(|| s.focus.clone())
    });
    if let Some(focus) = focus {
        focus.focus(window, cx);
    }
}

/// Opens the flyout at `position` (window coordinates), as a `ContextFlyout`
/// opens at the pointer.
pub(crate) fn open_at(state: &Entity<FlyoutState>, position: Point<Pixels>, window: &mut Window, cx: &mut App) {
    open(state, position, None, window, cx);
}

/// Opens the flyout under `target`, lined up with its left edge, or over it
/// when there's no room: it never covers the target.
pub(crate) fn open_under(state: &Entity<FlyoutState>, target: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    open(state, target.bottom_left(), Some(target.top()), window, cx);
}

fn open(state: &Entity<FlyoutState>, position: Point<Pixels>, exclude_top: Option<Pixels>, window: &mut Window, cx: &mut App) {
    let touch = window.last_input_was_touch();
    let focus = state.update(cx, |s, cx| {
        s.open = true;
        s.at = Some(position);
        s.exclude_top = exclude_top;
        s.opened_at = Instant::now();
        s.closed_at = None;
        s.menu = MenuState::new(touch);
        cx.notify();
        s.focus.clone()
    });
    focus.focus(window, cx);
}

/// What holds the keyboard focus while the flyout is open.
pub(crate) fn focus_handle(state: &Entity<FlyoutState>, cx: &App) -> FocusHandle {
    state.read(cx).focus.clone()
}

/// Presses inside `bounds` don't light-dismiss the flyout
/// (`OverlayInputPassThroughElement`).
pub(crate) fn set_pass_through(state: &Entity<FlyoutState>, bounds: Bounds<Pixels>, cx: &mut App) {
    if state.read(cx).trigger != bounds {
        state.update(cx, |s, _| s.trigger = bounds);
    }
}

/// Whether the flyout is showing, or still fading out.
pub(crate) fn is_visible(state: &Entity<FlyoutState>, cx: &App) -> bool {
    let s = state.read(cx);
    s.open || s.closed_at.is_some_and(|at| at.elapsed().as_millis() < CLOSE_MS as u128)
}

/// Adds a context flyout's popup beside `content`; it shows at the point it
/// was opened at with [`open_at`].
pub(crate) fn context_host(
    content: AnyElement,
    owner: &ElementId,
    flyout: AnyFlyout,
    state: Entity<FlyoutState>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let popup = popup(owner, flyout, state, window, cx);
    div().relative().child(content).children(popup).into_any_element()
}

/// Wraps the trigger so the flyout can be placed against it.
pub(crate) fn host(
    trigger: AnyElement,
    owner: &ElementId,
    flyout: AnyFlyout,
    state: Entity<FlyoutState>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let measure = {
        let state = state.clone();
        canvas(
            move |bounds, _, cx| {
                if state.read(cx).trigger != bounds {
                    state.update(cx, |s, _| s.trigger = bounds);
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    };
    let popup = popup(owner, flyout, state, window, cx);
    div()
        .relative()
        .child(trigger)
        .child(measure)
        .when_some(popup, |this, popup| this.child(div().absolute().left_0().bottom_0().child(popup)))
        .into_any_element()
}

pub(crate) fn popup(
    owner: &ElementId,
    flyout: AnyFlyout,
    state: Entity<FlyoutState>,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let now = Instant::now();
    let s = state.read(cx);
    let (open, opened_at, closed_at, height, width, trigger, focus, mut at) = (
        s.open,
        s.opened_at,
        s.closed_at,
        s.height,
        s.width,
        s.trigger,
        s.focus.clone(),
        s.at,
    );
    // Placement defaults to Top, centred on the target, and takes the other
    // side when there's no room
    let placement = match &flyout {
        AnyFlyout::Menu(menu) => menu.placement,
        AnyFlyout::Panel(panel) => panel.placement,
    }
    .unwrap_or_default();
    let placed = at.is_none().then(|| {
        use FlyoutPlacement::{Bottom, BottomEdgeAlignedLeft, Top, TopEdgeAlignedLeft};
        let x = match placement {
            Top | Bottom => f32::from(trigger.center().x) - width / 2.,
            TopEdgeAlignedLeft | BottomEdgeAlignedLeft => trigger.left().as_f32(),
        };
        let above = f32::from(trigger.top()) - MARGIN - height;
        let below = f32::from(trigger.bottom()) + MARGIN;
        let room_below = below + height <= window.viewport_size().height.as_f32() - MARGIN;
        let up = match placement {
            Top | TopEdgeAlignedLeft => above >= MARGIN || !room_below,
            Bottom | BottomEdgeAlignedLeft => !room_below && above >= MARGIN,
        };
        (point(px(x), px(if up { above } else { below })), up)
    });
    let mut up = placed.is_some_and(|(_, up)| up);
    if let (Some(at), Some(top)) = (at.as_mut(), s.exclude_top) {
        let above = top - px(height);
        if at.y + px(height + MARGIN) > window.viewport_size().height && above >= px(MARGIN) {
            at.y = above;
            up = true;
        }
    }
    let close_ms = motion_ms(CLOSE_MS, cx);
    let fade = match (open, closed_at) {
        (true, _) => 1.,
        (false, Some(at)) if close_ms > 0 => {
            let t = now.saturating_duration_since(at).as_secs_f32() * 1000. / close_ms as f32;
            if t >= 1. {
                return None;
            }
            1. - t
        }
        _ => return None,
    };
    if open {
        let state = state.clone();
        on_deactivate(owner, window, cx, move |_, cx| close(&state, cx));
    }
    let open_ms = motion_ms(OPEN_MS, cx);
    let progress = |ms: u32| {
        if ms == 0 || height == 0. {
            1.
        } else {
            (now.saturating_duration_since(opened_at).as_secs_f32() * 1000. / ms as f32).min(1.)
        }
    };
    let t = progress(open_ms);
    if (open && t < 1.) || !open || height == 0. {
        window.request_animation_frame();
    }
    let eased = 1. - OPEN_EASE.apply(t);
    let (slide, fade) = match &flyout {
        AnyFlyout::Menu(_) => (height * if up { CLOSED_RATIO } else { -CLOSED_RATIO } * eased, fade),
        AnyFlyout::Panel(_) => {
            // it slides in from the side away from the target
            let from = if up { PANEL_OFFSET } else { -PANEL_OFFSET };
            (from * eased, fade * progress(motion_ms(PANEL_FADE_MS, cx)))
        }
    };

    let (surface, subs, keys) = match flyout {
        AnyFlyout::Menu(menu) => {
            let menu = menu_flyout::build(owner, menu, &state, window, cx);
            (menu.surface, menu.subs, Some(menu.keys))
        }
        AnyFlyout::Panel(panel) => (panel_surface(panel, &state, window, cx), Vec::new(), None),
    };
    let radius = surface.radius;
    let measure = {
        let state = state.clone();
        canvas(
            move |bounds: Bounds<Pixels>, _, cx| {
                let (w, h) = (bounds.size.width.as_f32(), bounds.size.height.as_f32());
                let s = state.read(cx);
                if s.height != h || s.width != w || s.menu.panel != bounds {
                    state.update(cx, |s, _| {
                        s.menu.panel = bounds;
                        if s.height == 0. {
                            s.opened_at = Instant::now();
                        }
                        s.height = h;
                        s.width = w;
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    };
    let shadow_a = if cx.winui().is_dark() { 0.26 } else { 0.14 };
    let shadow = vec![BoxShadow {
        color: Hsla {
            h: 0.,
            s: 0.,
            l: 0.,
            a: shadow_a,
        },
        offset: point(px(0.), px(8.)),
        blur_radius: px(16.),
        spread_radius: px(0.),
        inset: false,
    }];
    let subs: Vec<_> = subs
        .into_iter()
        .map(|sub| {
            let t = if open_ms == 0 {
                1.
            } else {
                (now.saturating_duration_since(sub.opened_at).as_secs_f32() * 1000. / open_ms as f32).min(1.)
            };
            if t < 1. || sub.height == 0. {
                window.request_animation_frame();
            }
            let from = if sub.up { SUB_CLOSED_RATIO } else { -SUB_CLOSED_RATIO };
            let clip = div()
                .occlude()
                .overflow_hidden()
                .rounded(sub.surface.radius)
                .opacity(if sub.height == 0. { 0. } else { fade })
                .shadow(shadow.clone())
                .child(sub.surface.element.top(px(sub.height * from * (1. - OPEN_EASE.apply(t)))))
                .child(sub.measure);
            deferred(anchored().position(sub.position).child(clip)).with_priority(POPUP)
        })
        .collect();
    let watch = keys.is_some().then(|| menu_flyout::watch_pointer(&state));
    let surface = surface.element.top(px(slide)).children(watch);
    let dismiss = state.clone();
    let escape = state.clone();
    let clip = div()
        .id("winui-flyout-surface")
        .track_focus(&focus)
        .occlude()
        .overflow_hidden()
        .rounded(radius)
        .opacity(if height == 0. { 0. } else { fade })
        .shadow(shadow)
        .on_mouse_down_out(move |e, _, cx| {
            // a press on the trigger is left to its click, which toggles
            let s = dismiss.read(cx);
            if !s.trigger.contains(&e.position) && !s.menu.contains(&e.position) {
                close(&dismiss, cx);
            }
        })
        .on_key_down(move |e, window, cx| match &keys {
            Some(keys) => {
                if keys.press(&e.keystroke.key, &escape, window, cx) {
                    cx.stop_propagation();
                }
            }
            None if e.keystroke.key == "escape" => close(&escape, cx),
            None => {}
        })
        .child(surface)
        // outside the surface, whose absolute children leave its border out
        .child(measure);
    let anchor = anchored().snap_to_window_with_margin(px(MARGIN));
    let anchor = match at.or(placed.map(|(p, _)| p)) {
        Some(at) => anchor.position(at),
        None => anchor,
    };
    // popups are their own HWNDs in WinUI: above the NavigationView pane (priority 2)
    let popup = deferred(anchor.child(clip)).with_priority(POPUP);
    Some(div().child(popup).children(subs).into_any_element())
}

/// A border as XAML's layout rounding lays it out: whole device pixels, at
/// least one.
pub(crate) fn device_border(widths: [Pixels; 4], window: &Window) -> [Pixels; 4] {
    let scale = window.scale_factor();
    widths.map(|w| {
        if w > px(0.) {
            px((w.as_f32() * scale).floor().max(1.) / scale)
        } else {
            w
        }
    })
}

pub(crate) struct Surface {
    pub(crate) element: Div,
    pub(crate) radius: Pixels,
}

fn panel_surface(panel: Flyout, state: &Entity<FlyoutState>, window: &mut Window, cx: &mut App) -> Surface {
    let presenter = Template::get(styles::DEFAULT_FLYOUT_PRESENTER_STYLE).expect("flyout presenter template");
    let frame = Look::new(presenter, &[], None, cx);
    let [bl, bt, br, bb] = device_border(frame.edges(CONTROL, "BorderThickness"), window);
    let [pl, pt, pr, pb] = panel.padding.unwrap_or_else(|| frame.edges(CONTROL, "Padding"));
    let radius = frame.px(CONTROL, "CornerRadius");
    let text = frame.theme.color(keys::TEXT_FILL_COLOR_PRIMARY);
    let element = div()
        .relative()
        .min_w(frame.px(CONTROL, "MinWidth"))
        .max_w(frame.px(CONTROL, "MaxWidth"))
        .pl(pl + bl)
        .pt(pt + bt)
        .pr(pr + br)
        .pb(pb + bb)
        .rounded(radius)
        .bg(frame.color(CONTROL, "Background"))
        .border_color(frame.color(CONTROL, "BorderBrush"))
        .border_l(bl)
        .border_t(bt)
        .border_r(br)
        .border_b(bb)
        .text_color(text)
        .text_size(px(14.))
        .line_height(px(LINE))
        .child((panel.content)(FlyoutHandle(state.clone()), window, cx));
    Surface { element, radius }
}
