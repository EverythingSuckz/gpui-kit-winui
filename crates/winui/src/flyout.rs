use std::rc::Rc;
use std::sync::Arc;
use web_time::Instant;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, BoxShadow, Bounds, Div, ElementId, Entity, FocusHandle, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Point, SharedString, StatefulInteractiveElement as _, Styled as _, Window, anchored, canvas,
    deferred, div, point, px,
};

use crate::ActiveWinUiTheme as _;
use crate::templates::{CONTROL, Look, Template, styles};
use crate::tokens::keys;
use crate::visual::{Ease, VisualState, motion_ms, track_pointer};

type ItemHandler = Rc<dyn Fn(&mut Window, &mut App)>;

// MenuPopupThemeTransition (dxaml LayoutTransition_partial.cpp): the menu
// slides in from half its height inside its final clip, and fades to close
const OPEN_MS: u32 = 250;
const OPEN_EASE: Ease = Ease::Bezier([0., 0., 0., 1.]);
const CLOSED_RATIO: f32 = 0.5;
const CLOSE_MS: u32 = 83;
// PopupThemeTransition's timing lives in the OS; measured from WinUI Gallery: a 4px drop while fading in
const PANEL_OFFSET: f32 = 4.;
const PANEL_FADE_MS: u32 = 83;
// FlyoutBase::FlyoutMargin: from the placement target and the window's edges
pub(crate) const MARGIN: f32 = 4.;
const LINE: f32 = 19.;

/// One command in a [`MenuFlyout`].
pub struct MenuFlyoutItem {
    text: SharedString,
    icon: Option<SharedString>,
    disabled: bool,
    on_click: Option<ItemHandler>,
}

impl MenuFlyoutItem {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self { text: text.into(), icon: None, disabled: false, on_click: None }
    }

    /// A 16px glyph from the symbol font, e.g. `"\u{E725}"`.
    pub fn icon(mut self, glyph: impl Into<SharedString>) -> Self {
        self.icon = Some(glyph.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

enum Entry {
    Item(MenuFlyoutItem),
    Separator,
}

/// A WinUI 3 menu flyout, opened by the [`crate::Button`] it is given to with
/// [`crate::Button::flyout`]. Below the button, left edges aligned
/// (`BottomEdgeAlignedLeft`).
pub struct MenuFlyout {
    entries: Vec<Entry>,
}

impl MenuFlyout {
    pub fn new() -> Self {
        Self { entries: Vec::new() }
    }

    pub fn item(mut self, item: MenuFlyoutItem) -> Self {
        self.entries.push(Entry::Item(item));
        self
    }

    pub fn items(mut self, items: impl IntoIterator<Item = MenuFlyoutItem>) -> Self {
        self.entries.extend(items.into_iter().map(Entry::Item));
        self
    }

    pub fn separator(mut self) -> Self {
        self.entries.push(Entry::Separator);
        self
    }
}

impl Default for MenuFlyout {
    fn default() -> Self {
        Self::new()
    }
}

type PanelContent = Box<dyn FnOnce(FlyoutHandle, &mut Window, &mut App) -> AnyElement>;

/// A WinUI 3 flyout holding any content (`Flyout` with a `FlyoutPresenter`).
/// The content is built when it opens, and gets a [`FlyoutHandle`] to close it.
pub struct Flyout {
    content: PanelContent,
    placement: FlyoutPlacement,
    // a FlyoutPresenterStyle's Padding, as NavigationView's children flyout sets it
    padding: Option<[Pixels; 4]>,
}

/// `FlyoutBase.Placement`: the side of its target a flyout opens on, centred
/// along it. It takes the other side when there's no room.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum FlyoutPlacement {
    #[default]
    Top,
    Bottom,
}

impl Flyout {
    pub fn new<E: IntoElement>(content: impl FnOnce(FlyoutHandle, &mut Window, &mut App) -> E + 'static) -> Self {
        Self {
            content: Box::new(move |handle, window, cx| content(handle, window, cx).into_any_element()),
            placement: FlyoutPlacement::Top,
            padding: None,
        }
    }

    pub fn placement(mut self, placement: FlyoutPlacement) -> Self {
        self.placement = placement;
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
    focus: FocusHandle,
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
        focus: cx.focus_handle(),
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
    let focus = state.update(cx, |s, cx| {
        if s.open {
            s.close();
        } else {
            s.open = true;
            s.at = None;
            s.opened_at = Instant::now();
            s.closed_at = None;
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
    let focus = state.update(cx, |s, cx| {
        s.open = true;
        s.at = Some(position);
        s.opened_at = Instant::now();
        s.closed_at = None;
        cx.notify();
        s.focus.clone()
    });
    focus.focus(window, cx);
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

/// Wraps the trigger so the flyout can anchor to its bottom-left corner.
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
        .when_some(popup, |this, popup| {
            this.child(div().absolute().left_0().bottom_0().child(popup))
        })
        .into_any_element()
}

fn popup(
    owner: &ElementId,
    flyout: AnyFlyout,
    state: Entity<FlyoutState>,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let now = Instant::now();
    let s = state.read(cx);
    let (open, opened_at, closed_at, height, width, trigger, focus, at) =
        (s.open, s.opened_at, s.closed_at, s.height, s.width, s.trigger, s.focus.clone(), s.at);
    // a Flyout's Placement defaults to Top, centred on its target, and flips
    // below when there's no room above
    let panel_at = match (&flyout, at) {
        (AnyFlyout::Panel(panel), None) => {
            let x = f32::from(trigger.center().x) - width / 2.;
            let above = f32::from(trigger.top()) - MARGIN - height;
            let below = f32::from(trigger.bottom()) + MARGIN;
            let room_below = below + height <= window.viewport_size().height.as_f32() - MARGIN;
            let up = match panel.placement {
                FlyoutPlacement::Top => above >= MARGIN || !room_below,
                FlyoutPlacement::Bottom => !room_below && above >= MARGIN,
            };
            Some((point(px(x), px(if up { above } else { below })), up))
        }
        _ => None,
    };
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
        AnyFlyout::Menu(_) => (-height * CLOSED_RATIO * eased, fade),
        AnyFlyout::Panel(_) => {
            // it slides in from the side away from the target
            let from = if panel_at.is_some_and(|(_, above)| above) { PANEL_OFFSET } else { -PANEL_OFFSET };
            (from * eased, fade * progress(motion_ms(PANEL_FADE_MS, cx)))
        }
    };

    let surface = match flyout {
        AnyFlyout::Menu(menu) => menu_surface(owner, menu, &state, window, cx),
        AnyFlyout::Panel(panel) => panel_surface(panel, &state, window, cx),
    };
    let radius = surface.radius;
    let measure = {
        let state = state.clone();
        canvas(
            move |bounds: Bounds<Pixels>, _, cx| {
                let (w, h) = (bounds.size.width.as_f32(), bounds.size.height.as_f32());
                let s = state.read(cx);
                if s.height != h || s.width != w {
                    state.update(cx, |s, _| {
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
    let surface = surface.element.top(px(slide)).child(measure);
    let dismiss = state.clone();
    let escape = state.clone();
    let clip = div()
        .id("winui-flyout-surface")
        .when(at.is_none() && panel_at.is_none(), |d| d.mt(px(MARGIN)))
        .track_focus(&focus)
        .occlude()
        .overflow_hidden()
        .rounded(radius)
        .opacity(if height == 0. { 0. } else { fade })
        .shadow(vec![BoxShadow {
            color: Hsla { h: 0., s: 0., l: 0., a: shadow_a },
            offset: point(px(0.), px(8.)),
            blur_radius: px(16.),
            spread_radius: px(0.),
            inset: false,
        }])
        .on_mouse_down_out(move |e, _, cx| {
            // a press on the trigger is left to its click, which toggles
            if !dismiss.read(cx).trigger.contains(&e.position) {
                close(&dismiss, cx);
            }
        })
        .on_key_down(move |e, _, cx| {
            if e.keystroke.key == "escape" {
                close(&escape, cx);
            }
        })
        .child(surface);
    let anchor = anchored().snap_to_window_with_margin(px(MARGIN));
    let anchor = match at.or(panel_at.map(|(p, _)| p)) {
        Some(at) => anchor.position(at),
        None => anchor,
    };
    // popups are their own HWNDs in WinUI: above the NavigationView pane (priority 2)
    Some(deferred(anchor.child(clip)).with_priority(3).into_any_element())
}

struct Surface {
    element: Div,
    radius: Pixels,
}

fn panel_surface(panel: Flyout, state: &Entity<FlyoutState>, window: &mut Window, cx: &mut App) -> Surface {
    let presenter = Template::get(styles::DEFAULT_FLYOUT_PRESENTER_STYLE).expect("flyout presenter template");
    let frame = Look::new(presenter, &[], None, cx);
    let [bl, bt, br, bb] = frame.edges(CONTROL, "BorderThickness");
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

fn menu_surface(
    owner: &ElementId,
    menu: MenuFlyout,
    state: &Entity<FlyoutState>,
    window: &mut Window,
    cx: &mut App,
) -> Surface {
    let theme = cx.winui();
    let presenter = Template::get(styles::DEFAULT_MENU_FLYOUT_PRESENTER_STYLE).expect("menu flyout presenter template");
    let item_template = Template::get(styles::DEFAULT_MENU_FLYOUT_ITEM_STYLE).expect("menu flyout item template");
    let separator = Template::get(styles::DEFAULT_MENU_FLYOUT_SEPARATOR_STYLE).expect("menu flyout separator template");
    let frame = Look::new(presenter, &[], None, cx);
    let [bl, bt, br, bb] = frame.edges(CONTROL, "BorderThickness");
    let [pl, pt, pr, pb] = frame.edges(CONTROL, "Padding");
    let radius = frame.px(CONTROL, "CornerRadius");
    let border = frame.color(CONTROL, "BorderBrush");
    // the presenter's own background is transparent over a system acrylic
    // backdrop; in-app acrylic's colour stands in for it
    let bg = theme.color(keys::ACRYLIC_BACKGROUND_FILL_COLOR_DEFAULT_BRUSH);
    let sep_look = Look::new(separator, &[], None, cx);
    let sep_color = sep_look.color(CONTROL, "Background");
    let [_, sep_t, _, sep_b] = sep_look.edges(CONTROL, "Padding");
    let sep_h = theme.number(keys::MENU_FLYOUT_SEPARATOR_HEIGHT);
    let symbol = theme.symbol_font();
    let text = theme.color(keys::TEXT_FILL_COLOR_PRIMARY);

    let any_icon = menu.entries.iter().any(|e| matches!(e, Entry::Item(i) if i.icon.is_some()));
    let rows = menu.entries.into_iter().enumerate().map(|(index, entry)| match entry {
        Entry::Separator => div().w_full().mt(sep_t).mb(sep_b).h(px(sep_h)).bg(sep_color).into_any_element(),
        Entry::Item(item) => {
            let id = ElementId::NamedChild(Arc::new(owner.clone()), format!("winui-flyout-item-{index}").into());
            let visual = VisualState::of(&id, window, cx);
            let common = visual.read(cx).common(item.disabled).name();
            // menus opened by mouse, pen or keyboard use the narrow padding
            let placeholder = if any_icon { "IconPlaceholder" } else { "NoPlaceholder" };
            let look = Look::new(item_template, &[common, placeholder, "NarrowPadding"], None, cx);
            let [ml, mt, mr, mb] = look.edges("LayoutRoot", "Margin");
            let [pad_l, pad_t, pad_r, pad_b] = look.edges("LayoutRoot", "Padding");
            let [text_l, ..] = look.edges("TextBlock", "Margin");
            let fg = look.color("TextBlock", "Foreground");
            let icon_fg = look.color("IconContent", "Foreground");
            let on_click = item.on_click.clone();
            let closer = state.clone();
            let row = div()
                .id(id)
                .relative()
                .flex()
                .items_center()
                .ml(ml)
                .mt(mt)
                .mr(mr)
                .mb(mb)
                .pl(pad_l)
                .pt(pad_t)
                .pr(pad_r)
                .pb(pad_b)
                .rounded(look.px(CONTROL, "CornerRadius"))
                .bg(look.color("LayoutRoot", "Background"))
                .whitespace_nowrap()
                .text_size(look.px(CONTROL, "FontSize"))
                .line_height(px(LINE))
                .when_some(item.icon.filter(|_| any_icon), |this, icon| {
                    this.child(
                        div()
                            .absolute()
                            .left(pad_l)
                            .size(px(16.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .font_family(symbol.clone())
                            .text_size(px(16.))
                            .line_height(px(16.))
                            .text_color(icon_fg)
                            .child(icon),
                    )
                })
                .child(div().ml(text_l).text_color(fg).child(item.text))
                .when(!item.disabled, |this| {
                    this.on_click(move |_, window, cx| {
                        close(&closer, cx);
                        if let Some(on_click) = on_click.as_ref() {
                            on_click(window, cx);
                        }
                    })
                });
            track_pointer(row, &visual).into_any_element()
        }
    });

    // a column, so the items' 2px margins don't collapse into each other
    let element = div()
        .relative()
        .flex()
        .flex_col()
        .min_w(frame.px(CONTROL, "MinWidth"))
        .pl(pl + bl)
        .pt(pt + bt)
        .pr(pr + br)
        .pb(pb + bb)
        .rounded(radius)
        .bg(bg)
        .border_color(border)
        .border_l(bl)
        .border_t(bt)
        .border_r(br)
        .border_b(bb)
        .text_color(text)
        .children(rows);
    Surface { element, radius }
}
