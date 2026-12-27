use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use web_time::Instant;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Bounds, ElementId, Entity, FontWeight, InteractiveElement as _, IntoElement, MouseButton, ParentElement,
    Pixels, RenderOnce, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled, Window, canvas, point, px,
};

use crate::ActiveWinUiTheme as _;
use crate::flyout::{self, AnyFlyout, Flyout};
use crate::{ScrollViewer, tool_tip};
use crate::tokens::keys;
use crate::visual::{CommonState, Ease, ScalarTrack, Spring, VisualState, motion_ms, track_pointer};
use crate::zoom::div;

type SelectHandler = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;
type PaneHandler = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

// NavigationView's CompactModeThresholdWidth and ExpandedModeThresholdWidth
const COMPACT_THRESHOLD: f32 = 641.;
const EXPANDED_THRESHOLD: f32 = 1008.;

/// `PaneDisplayMode="Auto"`: how the pane sits beside the content at the
/// view's width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavDisplayMode {
    /// The pane is inline; closing it folds it to icons.
    Expanded,
    /// Icons only; an opened pane overlays the content.
    Compact,
    /// No pane; an opened pane overlays the content.
    Minimal,
}

impl NavDisplayMode {
    pub fn for_width(width: f32) -> Self {
        if width >= EXPANDED_THRESHOLD {
            Self::Expanded
        } else if width >= COMPACT_THRESHOLD {
            Self::Compact
        } else {
            Self::Minimal
        }
    }
}

// SplitView's ClosedCompactLeft <-> OpenInlineLeft transitions
const PANE_OPEN_MS: u32 = 200;
const PANE_CLOSE_MS: u32 = 100;
const PANE_EASE: Ease = Ease::Bezier([0., 0.35, 0.15, 1.]);
// NavigationView::PlayIndicatorAnimations: stretch toward the new item for the
// first third, then shrink into it
const INDICATOR_MS: u32 = 600;
const STRETCH_EASE: Ease = Ease::Bezier([0.9, 0.1, 1., 0.2]);
const SHRINK_EASE: Ease = Ease::Bezier([0.1, 0.9, 0.2, 1.]);
// PlayIndicatorNonSameLevelAnimations: items at different depths scale the
// old indicator out and the new one in, with Composition's default easing
const SCALE_EASE: Ease = Ease::Bezier([0.25, 0.1, 0.25, 1.]);
// children fold open and shut with Expander's content timings
const EXPAND_MS: u32 = 333;
const EXPAND_EASE: Ease = Ease::Bezier([0., 0., 0., 1.]);
const COLLAPSE_MS: u32 = 167;
const COLLAPSE_EASE: Ease = Ease::Bezier([1., 1., 0., 1.]);
// NavigationViewItemBase::c_itemIndentation
const INDENT: f32 = 31.;
const HEADER_HEIGHT: f32 = 40.;
// how far the indicator trails when it glides, by its speed
const TRAIL: f32 = 0.012;
const TRAIL_MAX: f32 = 48.;

/// An entry in a [`NavigationView`] pane.
#[derive(Clone)]
pub struct NavItem {
    kind: NavKind,
}

#[derive(Clone)]
enum NavKind {
    Item { id: SharedString, label: SharedString, icon: Option<SharedString>, children: Vec<NavItem>, badge: Option<Box<crate::InfoBadge>>, gear: bool },
    Header(SharedString),
    Separator,
}

impl NavItem {
    /// A selectable item. `id` is what [`NavigationView::on_select`] reports.
    pub fn item(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self { kind: NavKind::Item { id: id.into(), label: label.into(), icon: None, children: Vec::new(), badge: None, gear: false } }
    }

    /// The settings item (`IsSettingsVisible`): a gear that turns on hover and
    /// spins on release, as WinUI's AnimatedSettingsVisualSource does.
    pub fn settings(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        let mut item = Self::item(id, label).icon("\u{e713}");
        if let NavKind::Item { gear, .. } = &mut item.kind {
            *gear = true;
        }
        item
    }

    pub fn header(label: impl Into<SharedString>) -> Self {
        Self { kind: NavKind::Header(label.into()) }
    }

    pub fn separator() -> Self {
        Self { kind: NavKind::Separator }
    }

    /// A glyph from the symbol font (Segoe Fluent Icons), e.g. `"\u{E80F}"`.
    pub fn icon(mut self, glyph: impl Into<SharedString>) -> Self {
        if let NavKind::Item { icon, .. } = &mut self.kind {
            *icon = Some(glyph.into());
        }
        self
    }

    /// `NavigationViewItem.InfoBadge`: beside the label, or on the icon's corner when the pane is closed.
    pub fn info_badge(mut self, info_badge: crate::InfoBadge) -> Self {
        if let NavKind::Item { badge, .. } = &mut self.kind {
            *badge = Some(Box::new(info_badge));
        }
        self
    }

    /// Nested items; clicking the parent selects it and expands or collapses them.
    pub fn children(mut self, items: impl IntoIterator<Item = NavItem>) -> Self {
        if let NavKind::Item { children, .. } = &mut self.kind {
            children.extend(items);
        }
        self
    }

    fn contains(&self, target: &SharedString) -> bool {
        match &self.kind {
            NavKind::Item { id, children, .. } => id == target || children.iter().any(|c| c.contains(target)),
            _ => false,
        }
    }
}

/// `PaneDisplayMode`: where the menu sits. `Auto` follows the view's width.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PaneDisplayMode {
    #[default]
    Auto,
    /// The pane always open beside the content (Expanded).
    Left,
    /// An icon rail that opens over the content.
    LeftCompact,
    /// Hidden behind the menu button, opening over the content.
    LeftMinimal,
    /// The top-level items in a row above the content.
    Top,
}

/// WinUI's NavigationView in Left mode: a pane of items that opens to
/// `OpenPaneLength` or folds to icons, beside a rounded content area.
#[derive(IntoElement)]
pub struct NavigationView {
    id: ElementId,
    menu: Vec<NavItem>,
    footer: Vec<NavItem>,
    selected: Option<SharedString>,
    pane_open: bool,
    on_select: Option<SelectHandler>,
    on_pane_change: Option<PaneHandler>,
    pane_toggle: bool,
    display_mode: PaneDisplayMode,
    content: Vec<AnyElement>,
}

impl NavigationView {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            menu: Vec::new(),
            footer: Vec::new(),
            selected: None,
            pane_open: true,
            on_select: None,
            on_pane_change: None,
            pane_toggle: false,
            display_mode: PaneDisplayMode::Auto,
            content: Vec::new(),
        }
    }

    pub fn menu_items(mut self, items: impl IntoIterator<Item = NavItem>) -> Self {
        self.menu.extend(items);
        self
    }

    pub fn footer_items(mut self, items: impl IntoIterator<Item = NavItem>) -> Self {
        self.footer.extend(items);
        self
    }

    pub fn selected(mut self, id: Option<impl Into<SharedString>>) -> Self {
        self.selected = id.map(Into::into);
        self
    }

    pub fn pane_open(mut self, open: bool) -> Self {
        self.pane_open = open;
        self
    }

    /// Called when the view opens or closes the pane itself: closed on
    /// entering Compact or Minimal, open on entering Expanded, and closed
    /// when an overlaid pane is dismissed or an item in it is chosen.
    pub fn on_pane_change(mut self, handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_pane_change = Some(Rc::new(handler));
        self
    }

    /// `IsPaneToggleButtonVisible`: a menu button at the top of the pane.
    /// Off by default, for apps whose TitleBar has the toggle.
    pub fn pane_toggle(mut self, visible: bool) -> Self {
        self.pane_toggle = visible;
        self
    }

    pub fn on_select(mut self, handler: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }

    /// `PaneDisplayMode`; `Auto` by default.
    pub fn pane_display_mode(mut self, mode: PaneDisplayMode) -> Self {
        self.display_mode = mode;
        self
    }
}

impl ParentElement for NavigationView {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.content.extend(elements)
    }
}

#[derive(Default)]
struct NavState {
    expanded: HashSet<SharedString>,
    seeded: bool,
    // the pane width last aimed at, and the slide toward it
    pane_to: Option<f32>,
    pane: Option<ScalarTrack>,
    // the slide came from crossing a threshold: the content follows the pane
    // instead of jumping to the rail's width under it
    pane_inline: bool,
    shown: Option<SharedString>,
    anim: Option<IndicatorAnim>,
    // the selection as last rendered, and the row clicked since: any other change came
    // from the app (a search, a link, Back), and is brought into view
    selected: Option<SharedString>,
    clicked: Option<SharedString>,
    reveal: Option<Reveal>,
    scroll: ScrollHandle,
    // the menu's way to a revealed row, and the offset it set last
    scrolling: Option<(Spring, f32)>,
    glide: Option<Glide>,
    // each row's indicator y within its list (so a scroll moves it with the
    // rows), the row's depth, and the list (0 menu, 1 footer)
    tops: HashMap<SharedString, (f32, usize, usize)>,
    // children folding open (to 1) or shut (to 0)
    fold: HashMap<SharedString, ScalarTrack>,
    pane_top: f32,
    // window bounds of the rows with children, where a closed pane's flyout opens
    rows: HashMap<SharedString, Bounds<Pixels>>,
    list_origin: [f32; 2],
    menu_height: f32,
    menu_viewport: f32,
    mode: Option<NavDisplayMode>,
    // the view's own width: Auto mode follows it, as NavigationView::OnSizeChanged does
    width: Option<f32>,
}

#[derive(Clone, Copy, PartialEq)]
enum Reveal {
    /// The first render, or a pane opening: the row is simply there.
    Jump,
    Glide,
}

/// The indicator on its way to a revealed row, whose group may still be opening.
#[derive(Clone, Copy)]
struct Glide {
    x: Spring,
    y: Spring,
    // the list whose coordinates `y` is in; None (menu to footer) is the pane's
    list: Option<usize>,
}

impl Glide {
    /// Top and height now: the faster it goes, the longer it trails.
    fn frame(&self, dim: f32, now: Instant) -> (f32, f32) {
        let (y, speed) = (self.y.value(now), self.y.speed(now));
        let trail = (speed.abs() * TRAIL).min(TRAIL_MAX);
        (if speed > 0. { y - trail } else { y }, dim + trail)
    }
}

impl NavState {
    /// How far the children of `id` are folded open.
    fn shown(&self, id: &SharedString, open: bool, now: Instant) -> f32 {
        match self.fold.get(id) {
            Some(track) if open && !track.done(now) => track.value(now),
            _ => if open && self.expanded.contains(id) { 1. } else { 0. },
        }
    }

    fn set_expanded(&mut self, id: &SharedString, open: bool, now: Instant, cx: &App) {
        let from = self.fold.get(id).map_or(if open { 0. } else { 1. }, |t| t.value(now));
        if open {
            self.expanded.insert(id.clone());
        } else {
            self.expanded.remove(id);
        }
        let (to, ms, ease) = if open { (1., EXPAND_MS, EXPAND_EASE) } else { (0., COLLAPSE_MS, COLLAPSE_EASE) };
        let duration = Duration::from_millis(motion_ms(ms, cx) as u64);
        self.fold.insert(id.clone(), ScalarTrack { from, to, start: now, duration, ease });
    }

    /// The menu's scroll position once it has settled.
    fn scroll_to(&self) -> f32 {
        self.scrolling.map_or(-self.scroll.offset().y.as_f32(), |(spring, _)| spring.to)
    }
}

enum IndicatorAnim {
    // items at the same depth, menu or footer: one indicator stretches across the pane
    Stretch { from: (f32, usize), to: (f32, usize), depth: usize, start: Instant, duration: Duration },
    Scale { prev: SharedString, next: SharedString, next_below: bool, start: Instant, duration: Duration },
}

impl IndicatorAnim {
    fn t(&self, now: Instant) -> f32 {
        let (start, duration) = match self {
            Self::Stretch { start, duration, .. } | Self::Scale { start, duration, .. } => (*start, *duration),
        };
        now.saturating_duration_since(start).as_secs_f32() / duration.as_secs_f32().max(1e-6)
    }
}

#[derive(Clone)]
enum RowIndicator {
    Static,
    Hidden,
    Scale { prev: SharedString, next: SharedString, next_below: bool, p: f32 },
}

struct Slide {
    from: f32,
    to: f32,
    t: f32,
}

impl Slide {
    /// Top and height of the indicator now, or None once it has landed.
    fn frame(&self, dim: f32) -> Option<(f32, f32)> {
        let t = self.t;
        if t >= 1. {
            return None;
        }
        let span = (self.to - self.from).abs();
        let down = self.to > self.from;
        Some(if t < 1. / 3. {
            let len = dim + span * STRETCH_EASE.apply(t * 3.);
            (if down { self.from } else { self.from + dim - len }, len)
        } else {
            let len = dim + span * (1. - SHRINK_EASE.apply((t - 1. / 3.) * 1.5));
            (if down { self.to + dim - len } else { self.to }, len)
        })
    }
}

#[derive(Clone)]
struct Ctx {
    nav: ElementId,
    state: Entity<NavState>,
    on_select: Option<SelectHandler>,
    target: Option<SharedString>,
    indicator: RowIndicator,
    open: bool,
    now: Instant,
}

impl RenderOnce for NavigationView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| NavState::default());
        let now = Instant::now();

        state.update(cx, |s, cx| {
            let first = !std::mem::replace(&mut s.seeded, true);
            let clicked = s.clicked.take();
            if s.selected == self.selected {
                return;
            }
            s.selected = self.selected.clone();
            let Some(selected) = self.selected.as_ref().filter(|id| clicked.as_ref() != Some(id)) else { return };
            let mut groups = HashSet::new();
            collect_ancestors(&self.menu, selected, &mut groups);
            collect_ancestors(&self.footer, selected, &mut groups);
            for id in groups {
                if first {
                    s.expanded.insert(id);
                } else if !s.expanded.contains(&id) {
                    s.set_expanded(&id, true, now, cx);
                }
            }
            s.reveal = Some(if first { Reveal::Jump } else { Reveal::Glide });
        });

        let (open_ms, close_ms) = (motion_ms(PANE_OPEN_MS, cx), motion_ms(PANE_CLOSE_MS, cx));
        let open_len = 320.;
        let width = state.read(cx).width.unwrap_or(window.viewport_size().width.as_f32());
        let mode = match self.display_mode {
            PaneDisplayMode::Auto => NavDisplayMode::for_width(width),
            PaneDisplayMode::Left => NavDisplayMode::Expanded,
            PaneDisplayMode::LeftCompact => NavDisplayMode::Compact,
            PaneDisplayMode::LeftMinimal => NavDisplayMode::Minimal,
            PaneDisplayMode::Top => return render_top(self, window, cx),
        };
        let overlay = mode != NavDisplayMode::Expanded;
        let compact_len = match mode {
            NavDisplayMode::Minimal => 0.,
            _ => cx.winui().number(keys::NAVIGATION_VIEW_COMPACT_PANE_LENGTH),
        };
        let notify_pane = {
            let handler = self.on_pane_change.clone();
            move |open: bool, window: &mut Window, cx: &mut App| {
                if let Some(handler) = handler.clone() {
                    window.defer(cx, move |window, cx| handler(&open, window, cx));
                }
            }
        };
        // a new mode opens or closes the pane, as WinUI does on crossing a threshold
        let mut pane_open = self.pane_open;
        let last_mode = state.read(cx).mode;
        let mode_shift = last_mode.is_some_and(|m| m != mode);
        if last_mode != Some(mode) {
            state.update(cx, |s, _| s.mode = Some(mode));
            // a first render in Compact or Minimal starts closed too, as WinUI
            // closes the pane when it loads in an overlay mode
            if last_mode.is_some() || overlay {
                pane_open = !overlay;
                if pane_open != self.pane_open {
                    notify_pane(pane_open, window, cx);
                }
            }
        }
        state.update(cx, |s, _| {
            let to = if pane_open { open_len } else { compact_len };
            if let Some(was) = s.pane_to
                && was != to
            {
                let from = s.pane.as_ref().map_or(was, |t| t.value(now));
                let ms = if to > from { open_ms } else { close_ms };
                s.pane = Some(ScalarTrack { from, to, start: now, duration: Duration::from_millis(ms as u64), ease: PANE_EASE });
                s.pane_inline = mode_shift;
                // the closed pane lays its rows out differently
                if pane_open && s.reveal.is_none() {
                    s.reveal = Some(Reveal::Jump);
                }
            }
            s.pane_to = Some(to);
        });
        let pane_w = match &state.read(cx).pane {
            Some(track) => {
                if !track.done(now) {
                    window.request_animation_frame();
                }
                track.value(now)
            }
            None => if pane_open { open_len } else { compact_len },
        };
        let sliding_inline = state.read(cx).pane_inline && state.read(cx).pane.as_ref().is_some_and(|t| !t.done(now));

        // the indicator sits on the selected item, or on the nearest ancestor
        // whose children are folded away
        let expanded = state.read(cx).expanded.clone();
        let target = self.selected.as_ref().and_then(|sel| {
            visible_target(&self.menu, sel, &expanded, pane_open).or_else(|| visible_target(&self.footer, sel, &expanded, pane_open))
        });
        let indicator_ms = motion_ms(INDICATOR_MS, cx);
        let dim = cx.winui().number(keys::NAVIGATION_VIEW_SELECTION_INDICATOR_HEIGHT);
        let sizes = RowSizes::of(pane_open, cx);
        let unfolded = |id: &SharedString| if pane_open && expanded.contains(id) { 1. } else { 0. };
        // where the selected row will be once every fold has settled
        let place = target.as_ref().and_then(|id| {
            sizes.find(&self.menu, id, &unfolded).map(|p| (p, 0)).or_else(|| sizes.find(&self.footer, id, &unfolded).map(|p| (p, 1)))
        });
        let ind_top = |place: &Place| place.top + (sizes.row - dim) / 2.;
        state.update(cx, |s, _| {
            let reveal = s.reveal;
            // the top of the menu's viewport, in the pane, as last laid out
            let view_top = s.list_origin[0] - s.scroll.offset().y.as_f32() - s.pane_top;
            if s.shown != target && indicator_ms > 0 && reveal == Some(Reveal::Glide) && s.glide.is_none() {
                let from = match &s.anim {
                    Some(IndicatorAnim::Stretch { from, to, depth, .. }) if from.1 == to.1 => {
                        let slide = Slide { from: from.0, to: to.0, t: s.anim.as_ref().map_or(1., |a| a.t(now)) };
                        Some((slide.frame(dim).map_or(to.0, |f| f.0), *depth, to.1))
                    }
                    _ => s.shown.as_ref().and_then(|id| s.tops.get(id).copied()),
                };
                if let Some((mut y, depth, list)) = from {
                    // from off screen it comes in at the edge
                    if list == 0 {
                        let at = -s.scroll.offset().y.as_f32();
                        y = y.clamp(at - 2. * dim, at + s.menu_viewport + dim);
                    }
                    s.glide = Some(Glide { x: Spring::at(depth as f32 * INDENT, now), y: Spring::at(y, now), list: Some(list) });
                }
            }
            if s.menu_viewport > 0. {
                s.reveal = None;
                if let (Some(how), Some((place, 0))) = (reveal, &place) {
                    let max = (sizes.height(&self.menu, &unfolded) - s.menu_viewport).max(0.);
                    let to = into_view(s.scroll_to(), s.menu_viewport, sizes.row, place).clamp(0., max);
                    if to != s.scroll_to() {
                        if how == Reveal::Glide && indicator_ms > 0 {
                            let at = -s.scroll.offset().y.as_f32();
                            let spring = s.scrolling.map_or(Spring::at(at, now), |(spring, _)| spring);
                            s.scrolling = Some((spring.retarget(to, now), at));
                        } else {
                            s.scrolling = None;
                            s.scroll.set_offset(point(px(0.), px(-to)));
                        }
                    }
                }
            }
            if let Some((spring, last)) = &mut s.scrolling {
                let at = -s.scroll.offset().y.as_f32();
                // moved by hand: leave it there. At the end it may only be waiting for the group to unfold
                if (at - *last).abs() > 1. && (at - s.scroll.max_offset().y.as_f32()).abs() > 1. {
                    s.scrolling = None;
                } else {
                    let done = spring.done(now);
                    *last = if done { spring.to } else { spring.value(now) };
                    s.scroll.set_offset(point(px(0.), px(-*last)));
                    if done {
                        s.scrolling = None;
                    }
                }
            }
            if let Some(mut glide) = s.glide.take()
                && let Some((place, list)) = &place
            {
                if let Some(was) = glide.list.filter(|l| l != list) {
                    let shift = if was == 0 { view_top + s.scroll.offset().y.as_f32() } else { s.list_origin[1] - s.pane_top };
                    glide.y = glide.y.moved(shift, now);
                    glide.list = None;
                }
                let top = ind_top(place)
                    + match (glide.list, list) {
                        (Some(_), _) => 0.,
                        (None, 0) => view_top - s.scroll_to(),
                        (None, _) => s.list_origin[1] - s.pane_top,
                    };
                let x = place.depth as f32 * INDENT;
                if glide.y.to != top {
                    glide.y = glide.y.retarget(top, now);
                }
                if glide.x.to != x {
                    glide.x = glide.x.retarget(x, now);
                }
                let settled = glide.y.done(now) && glide.x.done(now) && s.scrolling.is_none() && s.fold.values().all(|t| t.done(now));
                s.anim = None;
                s.shown = target.clone();
                s.glide = (!settled).then_some(glide);
            }
            if s.shown != target {
                let duration = Duration::from_millis(indicator_ms as u64);
                s.anim = match (&s.shown, &target) {
                    (Some(old), Some(new)) if indicator_ms > 0 => match (s.tops.get(old), s.tops.get(new)) {
                        (Some(&(a, da, la)), Some(&(b, db, lb))) if da == db => {
                            Some(IndicatorAnim::Stretch { from: (a, la), to: (b, lb), depth: da, start: now, duration })
                        }
                        (Some(&(a, _, la)), Some(&(b, _, lb))) => Some(IndicatorAnim::Scale {
                            prev: old.clone(),
                            next: new.clone(),
                            next_below: (lb, b) > (la, a),
                            start: now,
                            duration,
                        }),
                        _ => None,
                    },
                    _ => None,
                };
                s.shown = target.clone();
            }
        });
        if state.read(cx).scrolling.is_some() || state.read(cx).glide.is_some() {
            window.request_animation_frame();
        }
        let theme = cx.winui();
        let pane_top = state.read(cx).pane_top;
        let mut stretch = None;
        let row_indicator = match &state.read(cx).anim {
            _ if state.read(cx).glide.is_some() => {
                stretch = state.read(cx).glide.map(|g| (g.x.value(now), g.frame(dim, now), g.list));
                RowIndicator::Hidden
            }
            Some(anim) if anim.t(now) < 1. => {
                window.request_animation_frame();
                match anim {
                    IndicatorAnim::Stretch { from, to, depth, .. } => {
                        // within one list it is drawn in that list's coordinates; across
                        // menu and footer, in the pane's, from where the lists sit now
                        let (from, to, list) = if from.1 == to.1 {
                            (from.0, to.0, Some(from.1))
                        } else {
                            let origin = state.read(cx).list_origin;
                            (from.0 + origin[from.1] - pane_top, to.0 + origin[to.1] - pane_top, None)
                        };
                        stretch = Slide { from, to, t: anim.t(now) }.frame(dim).map(|f| (*depth as f32 * INDENT, f, list));
                        RowIndicator::Hidden
                    }
                    IndicatorAnim::Scale { prev, next, next_below, .. } => RowIndicator::Scale {
                        prev: prev.clone(),
                        next: next.clone(),
                        next_below: *next_below,
                        p: SCALE_EASE.apply(anim.t(now)),
                    },
                }
            }
            _ => RowIndicator::Static,
        };

        let ctx = Ctx {
            nav: self.id.clone(),
            state: state.clone(),
            on_select: match (overlay && pane_open, self.on_select.clone()) {
                (true, Some(handler)) => {
                    let notify_pane = notify_pane.clone();
                    Some(Rc::new(move |id: &SharedString, window: &mut Window, cx: &mut App| {
                        handler(id, window, cx);
                        notify_pane(false, window, cx);
                    }) as SelectHandler)
                }
                (_, handler) => handler,
            },
            target,
            indicator: row_indicator,
            open: pane_open,
            now,
        };
        let [margin_l, ..] = theme.edges(keys::NAVIGATION_VIEW_ITEM_BUTTON_MARGIN);
        let ind_w = theme.number(keys::NAVIGATION_VIEW_SELECTION_INDICATOR_WIDTH);
        let ind_r = theme.number(keys::NAVIGATION_VIEW_SELECTION_INDICATOR_RADIUS);
        let ind_c = theme.color(keys::NAVIGATION_VIEW_SELECTION_INDICATOR_FOREGROUND);
        let [_, pane_pad_t, _, pane_pad_b] = theme.edges(keys::NAVIGATION_VIEW_PANE_CONTENT_GRID_MARGIN);
        let stretch_bar = |x: f32, top: f32, height: f32| {
            div()
                .absolute()
                .left(margin_l + px(x))
                .top(px(top))
                .w(px(ind_w))
                .h(px(height))
                .rounded(px(ind_r))
                .bg(ind_c)
        };
        let in_list = |index: usize| {
            stretch.and_then(|(x, (top, height), list)| (list == Some(index)).then(|| stretch_bar(x, top, height)))
        };
        let stretch = stretch.and_then(|(x, (top, height), list)| list.is_none().then(|| stretch_bar(x, top, height)));
        let pane_probe = {
            let state = state.clone();
            canvas(
                move |bounds: Bounds<Pixels>, _, cx| {
                    let y = bounds.origin.y.as_f32();
                    if state.read(cx).pane_top != y {
                        state.update(cx, |s, _| s.pane_top = y);
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
        };
        let list = |index: usize, items: &[NavItem], window: &mut Window, cx: &mut App| {
            let measure = {
                let state = state.clone();
                canvas(
                    move |bounds: Bounds<Pixels>, _, cx| {
                        let (y, h) = (bounds.origin.y.as_f32(), bounds.size.height.as_f32());
                        let s = state.read(cx);
                        if s.list_origin[index] != y || (index == 0 && s.menu_height != h) {
                            state.update(cx, |s, _| {
                                s.list_origin[index] = y;
                                if index == 0 {
                                    s.menu_height = h;
                                }
                            });
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0()
            };
            div()
                .relative()
                .flex()
                .flex_col()
                .child(measure)
                .children(render_items(items, 0, index, &ctx, window, cx))
                .children(in_list(index))
        };

        let menu = list(0, &self.menu, window, cx);
        let footer = (!self.footer.is_empty()).then(|| list(1, &self.footer, window, cx));
        let theme = cx.winui();
        let [_, sep_t, _, sep_b] = theme.edges(keys::NAVIGATION_VIEW_ITEM_SEPARATOR_MARGIN);
        let sep_h = theme.number(keys::NAVIGATION_VIEW_ITEM_SEPARATOR_HEIGHT);
        let sep_color = theme.color(keys::NAVIGATION_VIEW_ITEM_SEPARATOR_FOREGROUND);
        let scrolls = state.read(cx).menu_height > state.read(cx).menu_viewport + 0.5;
        let viewport_measure = {
            let state = state.clone();
            canvas(
                move |bounds: Bounds<Pixels>, window, cx| {
                    let h = bounds.size.height.as_f32();
                    if state.read(cx).menu_viewport != h {
                        state.update(cx, |s, _| s.menu_viewport = h);
                        if state.read(cx).reveal.is_some() {
                            window.request_animation_frame();
                        }
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
        };
        let [bl, bt, br, bb] = theme.edges(keys::NAVIGATION_VIEW_CONTENT_GRID_BORDER_THICKNESS);
        let content_radius = theme.radius(keys::OVERLAY_CORNER_RADIUS);

        let toggle = self.pane_toggle.then(|| {
            let notify_pane = notify_pane.clone();
            let [m_l, m_t, m_r, m_b] = theme.edges(keys::NAVIGATION_VIEW_BUTTON_HOLDER_GRID_MARGIN);
            div().flex_none().pl(m_l).pt(m_t).pr(m_r).pb(m_b).child(
                div()
                    .id("winui-nav-pane-toggle")
                    .w(px(theme.number(keys::PANE_TOGGLE_BUTTON_WIDTH)))
                    .h(px(theme.number(keys::PANE_TOGGLE_BUTTON_HEIGHT)))
                    .ml(px(4.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(theme.radius(keys::CONTROL_CORNER_RADIUS))
                    .hover(|d| d.bg(theme.color(keys::NAVIGATION_VIEW_BUTTON_BACKGROUND_POINTER_OVER)))
                    .active(|d| d.bg(theme.color(keys::NAVIGATION_VIEW_BUTTON_BACKGROUND_PRESSED)))
                    .font_family(theme.symbol_font())
                    .text_size(px(16.))
                    .child("\u{e700}")
                    .on_click(move |_, window, cx| notify_pane(!pane_open, window, cx)),
            )
        });
        let width_probe = {
            let state = state.clone();
            canvas(
                move |bounds: Bounds<Pixels>, window, cx| {
                    let w = bounds.size.width.as_f32();
                    if state.read(cx).width != Some(w) {
                        state.update(cx, |s, _| s.width = Some(w));
                        window.request_animation_frame();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
        };
        let pane_bg = if overlay && !sliding_inline && pane_w > compact_len + 0.5 {
            theme.color(keys::NAVIGATION_VIEW_DEFAULT_PANE_BACKGROUND)
        } else {
            theme.color(keys::NAVIGATION_VIEW_EXPANDED_PANE_BACKGROUND)
        };
        let pane_stroke = theme.color(keys::SURFACE_STROKE_COLOR_FLYOUT_BRUSH);
        let pane = div()
                    .flex_none()
                    .relative()
                    .w(px(pane_w))
                    .h_full()
                    .overflow_hidden()
                    .child(pane_probe)
                    .flex()
                    .flex_col()
                    .pt(pane_pad_t)
                    .pb(pane_pad_b)
                    .bg(pane_bg)
                    .children(toggle)
                    .child(
                        div()
                            .relative()
                            .w(px(open_len))
                            .flex_1()
                            .min_h_0()
                            .child(viewport_measure)
                            .child(ScrollViewer::new("winui-nav-menu").track_scroll(&state.read(cx).scroll).size_full().child(menu)),
                    )
                    .when(scrolls && footer.is_some(), |this| {
                        this.child(
                            div()
                                .flex_none()
                                .mt(sep_t)
                                .mb(sep_b + px(2.))
                                .h(px(sep_h))
                                .bg(sep_color),
                        )
                    })
                    .children(footer.map(|f| div().w(px(open_len)).flex_none().child(f)))
                    .children(stretch);
        let opened = overlay && !sliding_inline && pane_w > compact_len + 0.5;
        let pane = if overlay {
            div().flex_none().w(px(if sliding_inline { pane_w } else { compact_len })).h_full().relative().child(
                gpui_kit::deferred(
                    pane.absolute()
                        .top_0()
                        .left_0()
                        .occlude()
                        .when(opened, |p| p.border_r_1().border_color(pane_stroke).shadow_lg()),
                )
                .with_priority(2),
            )
        } else {
            pane
        };
        let dismiss = (overlay && pane_open).then(|| {
            let notify_pane = notify_pane.clone();
            gpui_kit::deferred(
                div()
                    .id("winui-nav-dismiss")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .on_mouse_down(gpui_kit::MouseButton::Left, move |_, window, cx| {
                        cx.stop_propagation();
                        notify_pane(false, window, cx);
                    }),
            )
            .with_priority(1)
        });

        div()
            .id(self.id)
            .relative()
            .flex()
            .size_full()
            .overflow_hidden()
            .child(width_probe)
            .child(pane)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .bg(theme.color(keys::NAVIGATION_VIEW_CONTENT_BACKGROUND))
                    .border_color(theme.color(keys::NAVIGATION_VIEW_CONTENT_GRID_BORDER_BRUSH))
                    .border_l(bl)
                    .border_t(bt)
                    .border_r(br)
                    .border_b(bb)
                    .rounded_tl(content_radius)
                    .overflow_hidden()
                    .children(self.content),
            )
            .children(dismiss)
            .into_any_element()
    }
}

/// `PaneDisplayMode="Top"`: the top-level items in a row (the top pane's
/// NavigationViewItemPresenter), the content below. Children and the
/// overflow menu are not built.
fn render_top(nav: NavigationView, window: &mut Window, cx: &mut App) -> AnyElement {
    let pane_h = cx.winui().number(keys::NAVIGATION_VIEW_TOP_PANE_HEIGHT);
    let items: Vec<AnyElement> = nav
        .menu
        .iter()
        .chain(nav.footer.iter())
        .filter_map(|item| match &item.kind {
            NavKind::Item { id, label, icon, badge, .. } => {
                let row_id = ElementId::NamedChild(Arc::new(nav.id.clone()), id.clone());
                let visual = VisualState::of(&row_id, window, cx);
                let common = visual.read(cx).common(false);
                let selected = nav.selected.as_ref() == Some(id);
                let t = cx.winui();
                let (bg, fg) = match (selected, common) {
                    (true, CommonState::Pressed) => {
                        (keys::TOP_NAVIGATION_VIEW_ITEM_BACKGROUND_SELECTED_PRESSED, keys::TOP_NAVIGATION_VIEW_ITEM_FOREGROUND_SELECTED_PRESSED)
                    }
                    (true, CommonState::PointerOver) => (
                        keys::TOP_NAVIGATION_VIEW_ITEM_BACKGROUND_SELECTED_POINTER_OVER,
                        keys::TOP_NAVIGATION_VIEW_ITEM_FOREGROUND_SELECTED_POINTER_OVER,
                    ),
                    (true, _) => (keys::TOP_NAVIGATION_VIEW_ITEM_BACKGROUND_SELECTED, keys::TOP_NAVIGATION_VIEW_ITEM_FOREGROUND_SELECTED),
                    (false, CommonState::Pressed) => {
                        (keys::TOP_NAVIGATION_VIEW_ITEM_BACKGROUND_PRESSED, keys::TOP_NAVIGATION_VIEW_ITEM_FOREGROUND_PRESSED)
                    }
                    (false, CommonState::PointerOver) => {
                        (keys::TOP_NAVIGATION_VIEW_ITEM_BACKGROUND_POINTER_OVER, keys::TOP_NAVIGATION_VIEW_ITEM_FOREGROUND_POINTER_OVER)
                    }
                    (false, _) => (keys::NAVIGATION_VIEW_ITEM_BACKGROUND, keys::TOP_NAVIGATION_VIEW_ITEM_FOREGROUND),
                };
                let [ml, mt, mr, mb] = t.edges(keys::NAVIGATION_VIEW_ITEM_BUTTON_MARGIN);
                let [cl, _, cr, _] = t.edges(keys::TOP_NAVIGATION_VIEW_ITEM_CONTENT_PRESENTER_MARGIN);
                let on_select = nav.on_select.clone();
                let target = id.clone();
                let item = div()
                    .id(row_id)
                    .relative()
                    .flex_none()
                    .h(px(pane_h))
                    .pl(ml)
                    .pt(mt)
                    .pr(mr)
                    .pb(mb)
                    .text_color(t.color(fg))
                    .child(
                        div()
                            .relative()
                            .h_full()
                            .flex()
                            .items_center()
                            .rounded(t.radius(keys::CONTROL_CORNER_RADIUS))
                            .bg(t.color(bg))
                            .children(icon.clone().map(|glyph| {
                                div()
                                    .flex_none()
                                    .ml(px(12.))
                                    .size(px(16.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .font_family(t.symbol_font())
                                    .text_size(px(16.))
                                    .line_height(px(16.))
                                    .child(glyph)
                            }))
                            .child(
                                div()
                                    .ml(if icon.is_some() { cl } else { px(12.) })
                                    .mr(cr)
                                    .text_size(px(14.))
                                    .line_height(px(20.))
                                    .whitespace_nowrap()
                                    .child(label.clone()),
                            )
                            // InfoBadgePresenter Margin="-16,0,2,13": tucked up against the label's end
                            .children(badge.clone().map(|badge| *badge).map(|badge| div().flex_none().ml(px(-16.)).mr(px(2.)).mb(px(13.)).child(badge)))
                            .when(selected, |d| {
                                d.child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .right_0()
                                        .bottom(px(4.) - mb)
                                        .flex()
                                        .justify_center()
                                        .child(
                                            div()
                                                .w(px(16.))
                                                .h(px(3.))
                                                .rounded(px(2.))
                                                .bg(t.color(keys::NAVIGATION_VIEW_SELECTION_INDICATOR_FOREGROUND)),
                                        ),
                                )
                            }),
                    )
                    .on_click(move |_, window, cx| {
                        if let Some(handler) = &on_select {
                            handler(&target, window, cx);
                        }
                    });
                Some(track_pointer(item, &visual).into_any_element())
            }
            _ => None,
        })
        .collect();
    let t = cx.winui();
    div()
        .id(nav.id.clone())
        .flex()
        .flex_col()
        .size_full()
        .overflow_hidden()
        .child(div().flex().flex_none().h(px(pane_h)).bg(t.color(keys::NAVIGATION_VIEW_TOP_PANE_BACKGROUND)).children(items))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .bg(t.color(keys::NAVIGATION_VIEW_CONTENT_BACKGROUND))
                .border_t_1()
                .border_color(t.color(keys::NAVIGATION_VIEW_CONTENT_GRID_BORDER_BRUSH))
                .overflow_hidden()
                .children(nav.content),
        )
        .into_any_element()
}

fn collect_ancestors(items: &[NavItem], target: &SharedString, out: &mut HashSet<SharedString>) -> bool {
    for item in items {
        if let NavKind::Item { id, children, .. } = &item.kind {
            if id == target {
                return true;
            }
            if collect_ancestors(children, target, out) {
                out.insert(id.clone());
                return true;
            }
        }
    }
    false
}

fn visible_target(
    items: &[NavItem],
    target: &SharedString,
    expanded: &HashSet<SharedString>,
    open: bool,
) -> Option<SharedString> {
    for item in items {
        if let NavKind::Item { id, children, .. } = &item.kind {
            if id == target {
                return Some(id.clone());
            }
            if item.contains(target) {
                if open && expanded.contains(id) {
                    return visible_target(children, target, expanded, open);
                }
                return Some(id.clone());
            }
        }
    }
    None
}

fn render_items(
    items: &[NavItem],
    depth: usize,
    list: usize,
    ctx: &Ctx,
    window: &mut Window,
    cx: &mut App,
) -> Vec<AnyElement> {
    let mut out = Vec::new();
    for item in items {
        match &item.kind {
            NavKind::Header(label) => {
                let theme = cx.winui();
                let [ml, _, mr, _] = theme.edges(keys::NAVIGATION_VIEW_ITEM_INNER_HEADER_MARGIN);
                out.push(
                    div()
                        .flex()
                        .items_center()
                        .h(px(if ctx.open { HEADER_HEIGHT } else { 0. }))
                        .overflow_hidden()
                        .pl(ml)
                        .pr(mr)
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.color(keys::NAVIGATION_VIEW_ITEM_HEADER_FOREGROUND))
                        .whitespace_nowrap()
                        .child(label.clone())
                        .into_any_element(),
                );
            }
            NavKind::Separator => {
                let theme = cx.winui();
                let [_, mt, _, mb] = theme.edges(keys::NAVIGATION_VIEW_ITEM_SEPARATOR_MARGIN);
                out.push(
                    div()
                        .mt(mt)
                        .mb(mb)
                        .h(px(theme.number(keys::NAVIGATION_VIEW_ITEM_SEPARATOR_HEIGHT)))
                        .bg(theme.color(keys::NAVIGATION_VIEW_ITEM_SEPARATOR_FOREGROUND))
                        .into_any_element(),
                );
            }
            NavKind::Item { id, label, icon, children, badge, gear } => {
                let shown = ctx.state.read(cx).shown(id, ctx.open, ctx.now);
                if ctx.open && ctx.state.read(cx).fold.get(id).is_some_and(|t| !t.done(ctx.now)) {
                    window.request_animation_frame();
                }
                out.push(render_row(id, label, icon.as_ref(), *gear, badge.as_deref(), children, shown, depth, list, ctx, window, cx));
                if shown >= 1. {
                    out.extend(render_items(children, depth + 1, list, ctx, window, cx));
                } else if shown > 0. {
                    // the rows slide down from under their parent, as Expander's content does
                    let s = ctx.state.read(cx);
                    let full = RowSizes::of(true, cx).height(children, &|id| s.shown(id, true, ctx.now));
                    out.push(
                        div()
                            .flex_none()
                            .h(px(full * shown))
                            .overflow_hidden()
                            .child(
                                div()
                                    .relative()
                                    .top(px(-full * (1. - shown)))
                                    .flex()
                                    .flex_col()
                                    .children(render_items(children, depth + 1, list, ctx, window, cx)),
                            )
                            .into_any_element(),
                    );
                }
            }
        }
    }
    out
}

/// What the rows measure, for placing them before they have been laid out.
struct RowSizes {
    row: f32,
    header: f32,
    separator: f32,
}

/// A row's top within its list, and that of the group it is in.
struct Place {
    top: f32,
    depth: usize,
    group: Option<f32>,
}

impl RowSizes {
    fn of(open: bool, cx: &App) -> Self {
        let theme = cx.winui();
        let [_, mt, _, mb] = theme.edges(keys::NAVIGATION_VIEW_ITEM_BUTTON_MARGIN);
        let [_, st, _, sb] = theme.edges(keys::NAVIGATION_VIEW_ITEM_SEPARATOR_MARGIN);
        Self {
            row: theme.number(keys::NAVIGATION_VIEW_ITEM_ON_LEFT_MIN_HEIGHT) + (mt + mb).as_f32(),
            header: if open { HEADER_HEIGHT } else { 0. },
            separator: theme.number(keys::NAVIGATION_VIEW_ITEM_SEPARATOR_HEIGHT) + (st + sb).as_f32(),
        }
    }

    /// `shown` is how far an item's children are folded open.
    fn height(&self, items: &[NavItem], shown: &dyn Fn(&SharedString) -> f32) -> f32 {
        items
            .iter()
            .map(|item| match &item.kind {
                NavKind::Item { id, children, .. } => {
                    let part = shown(id);
                    self.row + if part > 0. { part * self.height(children, shown) } else { 0. }
                }
                NavKind::Header(_) => self.header,
                NavKind::Separator => self.separator,
            })
            .sum()
    }

    fn find(&self, items: &[NavItem], target: &SharedString, shown: &dyn Fn(&SharedString) -> f32) -> Option<Place> {
        let mut top = 0.;
        for item in items {
            if let NavKind::Item { id, children, .. } = &item.kind {
                if id == target {
                    return Some(Place { top, depth: 0, group: None });
                }
                if shown(id) > 0.
                    && let Some(inner) = self.find(children, target, shown)
                {
                    let below = top + self.row;
                    return Some(Place {
                        top: below + inner.top,
                        depth: inner.depth + 1,
                        group: Some(inner.group.map_or(top, |g| below + g)),
                    });
                }
            }
            top += self.height(std::slice::from_ref(item), shown);
        }
        None
    }
}

/// Where to scroll from `at` so the row is in view: no further than it takes, with
/// some rows around it, and its group's own row too when both fit.
fn into_view(at: f32, viewport: f32, row: f32, place: &Place) -> f32 {
    let bottom = place.top + row;
    let room = (2. * row).min((viewport - row) / 2.).max(0.);
    if bottom > at + viewport {
        bottom + room - viewport
    } else if place.top < at {
        let top = place.top - room;
        place.group.filter(|g| bottom - g <= viewport).map_or(top, |g| g.min(top))
    } else {
        at
    }
}

fn toggle(state: &Entity<NavState>, id: &SharedString, window: &mut Window, cx: &mut App) {
    let now = Instant::now();
    state.update(cx, |s, cx| {
        let open = !s.expanded.contains(id);
        s.set_expanded(id, open, now, cx);
        cx.notify();
    });
    window.refresh();
}

// the chevron's column, and what follows it in the row
const ARROW: f32 = 40.;
const CONTENT_END: f32 = 14.;

#[allow(clippy::too_many_arguments)]
fn render_row(
    id: &SharedString,
    label: &SharedString,
    icon: Option<&SharedString>,
    gear: bool,
    badge: Option<&crate::InfoBadge>,
    children: &[NavItem],
    // how far the children are folded open: the chevron turns with it
    shown: f32,
    depth: usize,
    list: usize,
    ctx: &Ctx,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let has_children = !children.is_empty();
    // a closed pane shows children in a flyout beside the row (NavigationViewItem's ChildrenFlyout)
    let in_flyout = has_children && !ctx.open && depth == 0;
    let row_id = ElementId::NamedChild(Arc::new(ctx.nav.clone()), id.clone());
    let flyout_state = in_flyout.then(|| flyout::state(&row_id, window, cx));
    let visual = VisualState::of(&row_id, window, cx);
    let common = visual.read(cx).common(false);
    let selected = ctx.target.as_ref() == Some(id);
    let arrow_id = ElementId::NamedChild(Arc::new(row_id.clone()), "arrow".into());
    let arrow_visual = (has_children && !in_flyout).then(|| VisualState::of(&arrow_id, window, cx));
    let gear_angle = gear.then(|| gear_angle(&row_id, common, window, cx));
    let theme = cx.winui();

    let (bg, fg) = match (selected, common) {
        (true, CommonState::Pressed) => {
            (keys::NAVIGATION_VIEW_ITEM_BACKGROUND_SELECTED_PRESSED, keys::NAVIGATION_VIEW_ITEM_FOREGROUND_SELECTED_PRESSED)
        }
        (true, CommonState::PointerOver) => (
            keys::NAVIGATION_VIEW_ITEM_BACKGROUND_SELECTED_POINTER_OVER,
            keys::NAVIGATION_VIEW_ITEM_FOREGROUND_SELECTED_POINTER_OVER,
        ),
        (true, _) => (keys::NAVIGATION_VIEW_ITEM_BACKGROUND_SELECTED, keys::NAVIGATION_VIEW_ITEM_FOREGROUND_SELECTED),
        (false, CommonState::Pressed) => {
            (keys::NAVIGATION_VIEW_ITEM_BACKGROUND_PRESSED, keys::NAVIGATION_VIEW_ITEM_FOREGROUND_PRESSED)
        }
        (false, CommonState::PointerOver) => {
            (keys::NAVIGATION_VIEW_ITEM_BACKGROUND_POINTER_OVER, keys::NAVIGATION_VIEW_ITEM_FOREGROUND_POINTER_OVER)
        }
        (false, _) => (keys::NAVIGATION_VIEW_ITEM_BACKGROUND, keys::NAVIGATION_VIEW_ITEM_FOREGROUND),
    };
    let fg = theme.color(fg);
    let [ml, mt, mr, mb] = theme.edges(keys::NAVIGATION_VIEW_ITEM_BUTTON_MARGIN);
    let [cp_l, _, cp_r, _] = theme.edges(keys::NAVIGATION_VIEW_ITEM_CONTENT_PRESENTER_MARGIN);
    let [_, _, chev_r, _] = theme.edges(keys::NAVIGATION_VIEW_ITEM_EXPAND_CHEVRON_MARGIN);
    let min_h = theme.number(keys::NAVIGATION_VIEW_ITEM_ON_LEFT_MIN_HEIGHT);
    let compact_len = theme.number(keys::NAVIGATION_VIEW_COMPACT_PANE_LENGTH);
    // IconCollapsed shrinks the column to 8
    let icon_w = if icon.is_some() { theme.number(keys::NAVIGATION_VIEW_COMPACT_PANE_LENGTH) - 8. } else { 8. };
    let icon_h = theme.number(keys::NAVIGATION_VIEW_ITEM_ON_LEFT_ICON_BOX_HEIGHT);
    let ind_w = theme.number(keys::NAVIGATION_VIEW_SELECTION_INDICATOR_WIDTH);
    let ind_h = theme.number(keys::NAVIGATION_VIEW_SELECTION_INDICATOR_HEIGHT);
    let chevron_size = theme.number(keys::NAVIGATION_VIEW_ITEM_EXPANDED_GLYPH_FONT_SIZE);
    let symbol = theme.symbol_font();
    // the indicator's offset and height in its slot this frame
    let indicator = match &ctx.indicator {
        RowIndicator::Static => selected.then_some((0., ind_h)),
        RowIndicator::Hidden => None,
        RowIndicator::Scale { prev, next, next_below, p } => {
            // the old one shrinks toward the new, which grows from the side nearest the old
            if prev == id {
                let h = ind_h * (1. - p);
                Some((if *next_below { ind_h - h } else { 0. }, h))
            } else if next == id {
                let h = ind_h * p;
                Some((if *next_below { 0. } else { ind_h - h }, h))
            } else {
                None
            }
        }
    };

    let measure = {
        let state = ctx.state.clone();
        let id = id.clone();
        canvas(
            move |bounds: Bounds<Pixels>, _, cx| {
                // rows inside a children flyout have no list of their own
                if list >= 2 {
                    return;
                }
                let s = state.read(cx);
                // the list's probe paints first, so its origin is this frame's
                let top = bounds.origin.y.as_f32() + (bounds.size.height.as_f32() - ind_h) / 2. - s.list_origin[list];
                if s.tops.get(&id) != Some(&(top, depth, list)) || (has_children && s.rows.get(&id) != Some(&bounds)) {
                    state.update(cx, |s, _| {
                        s.tops.insert(id.clone(), (top, depth, list));
                        if has_children {
                            s.rows.insert(id, bounds);
                        }
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    };

    let click = {
        let state = ctx.state.clone();
        let on_select = ctx.on_select.clone();
        let id = id.clone();
        let flyout_state = flyout_state.clone();
        move |_: &gpui_kit::ClickEvent, window: &mut Window, cx: &mut App| {
            state.update(cx, |s, _| s.clicked = Some(id.clone()));
            // SelectsOnInvoked: a parent is selected as well as expanded
            if has_children && let Some(handler) = &on_select {
                handler(&id, window, cx);
            }
            if let Some(fs) = &flyout_state {
                if flyout::is_open(fs, cx) {
                    flyout::close(fs, cx);
                } else if let Some(row) = state.read(cx).rows.get(&id).copied() {
                    // RightEdgeAlignedTop off the rail (rows keep the open pane's width under its clip),
                    // with the presenter's -4 top margin lining it up with the item
                    let at = point(row.left() + px(compact_len + flyout::MARGIN), row.top() + mt - px(4.));
                    flyout::open_at(fs, at, window, cx);
                }
            } else if has_children {
                toggle(&state, &id, window, cx);
            } else if let Some(handler) = &on_select {
                handler(&id, window, cx);
            }
        }
    };

    // WinUI's chevron belongs to the row; here it folds the children without selecting it
    let arrow = arrow_visual.map(|arrow_visual| {
        let fill = match arrow_visual.read(cx).common(false) {
            CommonState::PointerOver => keys::SUBTLE_FILL_COLOR_SECONDARY_BRUSH,
            CommonState::Pressed => keys::SUBTLE_FILL_COLOR_TERTIARY_BRUSH,
            _ => keys::SUBTLE_FILL_COLOR_TRANSPARENT_BRUSH,
        };
        let (state, id) = (ctx.state.clone(), id.clone());
        track_pointer(
            div()
                .id(arrow_id)
                .absolute()
                .top(mt)
                .bottom(mb)
                .right(mr)
                // up to the row's edge, a finger's width
                .w(px(ARROW + CONTENT_END) + chev_r - mr)
                .pr(px(CONTENT_END) + chev_r - mr)
                .flex()
                .items_center()
                .child(
                    div()
                        .w(px(ARROW))
                        .h(px(min_h - 8.))
                        .rounded(theme.radius(keys::CONTROL_CORNER_RADIUS))
                        .bg(theme.color(fill))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(crate::visual::chevron(shown, px(chevron_size), fg)),
                )
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    toggle(&state, &id, window, cx);
                }),
            &arrow_visual,
        )
    });
    let row = track_pointer(
        div()
            .id(row_id.clone())
            .relative()
            .flex()
            .items_center()
            // margins inside a whole-pixel slot: as margins they round down at 125%
            .min_h(px(min_h) + mt + mb)
            .pl(ml)
            .pr(mr)
            .text_color(fg)
            .child(measure)
            .child(
                div()
                    .absolute()
                    .left(ml)
                    .top(mt)
                    .right(mr)
                    .bottom(mb)
                    .rounded(theme.radius(keys::CONTROL_CORNER_RADIUS))
                    .bg(theme.color(bg)),
            )
            .children(indicator.map(|(top, h)| {
                    div()
                        .absolute()
                        // inside PresenterContentRootGrid, which takes the item's indentation
                        .left(ml + px(depth as f32 * INDENT))
                        .top(px((min_h - ind_h) / 2. + top) + mt)
                        .w(px(ind_w))
                        .h(px(h))
                        .rounded(px(theme.number(keys::NAVIGATION_VIEW_SELECTION_INDICATOR_RADIUS)))
                        .bg(theme.color(keys::NAVIGATION_VIEW_SELECTION_INDICATOR_FOREGROUND))
            }))
            .child(
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .flex_1()
                    .min_w_0()
                    .ml(px(depth as f32 * INDENT))
                    .mr(px(CONTENT_END))
                    .child(
                        div()
                            .flex_none()
                            .w(px(icon_w))
                            .flex()
                            .justify_center()
                            .font_family(symbol.clone())
                            .text_size(px(icon_h))
                            .line_height(px(icon_h))
                            .map(|this| match gear_angle {
                                Some(angle) => this.child(crate::visual::settings_gear(angle, px(icon_h), fg)),
                                None => this.children(icon.cloned()),
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .ml(cp_l)
                            .mr(cp_r)
                            .text_size(px(14.))
                            .line_height(px(20.))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(label.clone()),
                    )
                    .when_some(badge.filter(|_| ctx.open).cloned(), |this, badge| this.child(badge.flex_none()))
                    .when(has_children, |this| {
                        this.child(
                            div()
                                .flex_none()
                                .w(px(ARROW))
                                .mr(chev_r)
                                .flex()
                                .justify_center()
                                .when(in_flyout, |d| d.child(crate::visual::chevron(shown, px(chevron_size), fg))),
                        )
                    }),
            )
            // ClosedCompactAndTopLevelItem: the badge moves onto the icon's top right corner, margin 0,2,2,0
            .when_some(badge.filter(|_| !ctx.open).cloned(), |this, badge| {
                this.child(
                    div().absolute().left_0().top(mt + px(2.)).w(px(compact_len) - mr - px(2.)).flex().justify_end().child(badge),
                )
            })
            .when(!ctx.open, |this| this.tooltip(tool_tip(label.clone())))
            .on_click(click)
            .children(arrow),
        &visual,
    )
    .into_any_element();
    let Some(fs) = flyout_state else { return row };
    let mut inner = ctx.clone();
    inner.open = true;
    inner.indicator = RowIndicator::Static;
    let selected = ctx.state.read(cx).shown.clone();
    let children: Vec<NavItem> = children.to_vec();
    let [fl, ft, fr, fb] = theme.edges(keys::NAVIGATION_VIEW_ITEM_CHILDREN_MENU_FLYOUT_PADDING);
    let panel = Flyout::new(move |handle, window, cx| {
        let expanded = inner.state.read(cx).expanded.clone();
        let sel = inner.state.read(cx).shown.clone().or(selected);
        inner.target = sel.and_then(|sel| visible_target(&children, &sel, &expanded, true));
        if let Some(handler) = inner.on_select.clone() {
            inner.on_select = Some(Rc::new(move |id: &SharedString, window: &mut Window, cx: &mut App| {
                handle.hide(cx);
                handler(id, window, cx);
            }));
        }
        div().flex().flex_col().children(render_items(&children, 0, 2, &inner, window, cx))
    })
    .padding([fl, ft, fr, fb]);
    flyout::context_host(row, &row_id, AnyFlyout::Panel(panel), fs, window, cx)
}

// AnimatedSettingsVisualSource's markers: a press turns the gear to -20 degrees in
// 9 frames and the release spins it on to 360 in 39 (60fps). NavigationView's
// settings item plays no pointer-over segment, so hovering leaves it still.
fn gear_angle(row: &ElementId, common: CommonState, window: &mut Window, cx: &mut App) -> f32 {
    let id = ElementId::NamedChild(Arc::new(row.clone()), "gear".into());
    let state = window.use_keyed_state(id, cx, |_, _| (CommonState::Normal, None::<ScalarTrack>));
    let now = Instant::now();
    let (last, track) = *state.read(cx);
    // a finished spin rests at 360: start the next turn from the same pose at 0
    let angle = track.as_ref().map_or(0., |t| t.value(now)).rem_euclid(360.);
    let angle = if angle > 340. { angle - 360. } else { angle };
    let spinning = track.as_ref().is_some_and(|t| t.to == 360. && !t.done(now));
    if common != last {
        let next = match (last, common) {
            (CommonState::Pressed, CommonState::PointerOver) => Some((360., 650, Ease::Bezier([0., 0., 0., 1.]))),
            // a spin carries on when the pointer leaves or comes back
            _ if spinning => None,
            (_, CommonState::Pressed) => Some((-20., 150, Ease::Bezier([0.167, 0.167, 1., 1.]))),
            // pressed and dragged away: back to rest without a jump
            _ if angle.abs() > 0.01 && angle < 0. => Some((0., 150, Ease::Bezier([0., 0., 0., 1.]))),
            _ => None,
        };
        let ms = next.map_or(0, |(_, ms, _)| motion_ms(ms, cx));
        state.update(cx, |s, _| {
            s.0 = common;
            if let Some((to, _, ease)) = next {
                s.1 = Some(ScalarTrack { from: angle, to, start: now, duration: Duration::from_millis(ms as u64), ease });
            }
        });
    }
    let track = state.read(cx).1;
    if track.as_ref().is_some_and(|t| !t.done(now)) {
        window.request_animation_frame();
    }
    track.map_or(0., |t| t.value(now))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{Context, Render, TestAppContext, VisualTestContext};

    struct Nav {
        page: SharedString,
        state: Option<Entity<NavState>>,
    }

    impl Render for Nav {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.state = Some(window.use_keyed_state(ElementId::from("nav"), cx, |_, _| NavState::default()));
            let this = cx.entity().downgrade();
            let group = |g: usize| {
                NavItem::item(format!("g{g}"), format!("Group {g}"))
                    .children((0..6).map(move |i| NavItem::item(format!("g{g}-{i}"), format!("Item {i}"))))
            };
            // rendered here, not as an element, so both read the same state
            div().w(px(1200.)).h(px(500.)).child(
                NavigationView::new("nav")
                    .menu_items([NavItem::item("home", "Home"), NavItem::separator(), NavItem::header("Controls")])
                    .menu_items((0..12).map(group))
                    .footer_items([NavItem::item("settings", "Settings")])
                    .selected(Some(self.page.clone()))
                    .on_select(move |id, _, cx| {
                        let id = id.clone();
                        this.update(cx, |n, cx| {
                            n.page = id;
                            cx.notify();
                        })
                        .ok();
                    })
                    .render(window, cx),
            )
        }
    }

    fn open<'a>(page: &str, reduce_motion: bool, cx: &'a mut TestAppContext) -> (Entity<Nav>, &'a mut VisualTestContext) {
        cx.update(|cx| {
            crate::init(cx);
            cx.set_reduce_motion(reduce_motion);
        });
        let page = SharedString::from(page.to_string());
        let (nav, cx) = cx.add_window_view(|_, _| Nav { page, state: None });
        frames(0, cx);
        (nav, cx)
    }

    /// Draws for `ms`, and a few frames more.
    fn frames(ms: u64, cx: &mut VisualTestContext) {
        let end = Instant::now() + Duration::from_millis(ms);
        let mut left = 4;
        while left > 0 {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(4));
            if Instant::now() >= end {
                left -= 1;
            }
        }
    }

    fn go(nav: &Entity<Nav>, page: &str, cx: &mut VisualTestContext) {
        let page = SharedString::from(page.to_string());
        nav.update(cx, |n, cx| {
            n.page = page;
            cx.notify();
        });
    }

    fn read<R>(nav: &Entity<Nav>, cx: &mut VisualTestContext, f: impl FnOnce(&NavState) -> R) -> R {
        nav.read_with(cx, |n, cx| f(n.state.as_ref().unwrap().read(cx)))
    }

    /// The indicator of `id` as laid out, from the top of the menu's viewport.
    fn in_view(nav: &Entity<Nav>, id: &str, cx: &mut VisualTestContext) -> bool {
        read(nav, cx, |s| {
            let (top, _, list) = s.tops[id];
            let y = top + s.scroll.offset().y.as_f32();
            list == 0 && s.shown.as_deref() == Some(id) && y >= 0. && y + 16. <= s.menu_viewport
        })
    }

    #[gpui_kit::test]
    fn a_page_opened_elsewhere_is_shown_in_the_menu(cx: &mut TestAppContext) {
        for reduce_motion in [true, false] {
            let (nav, cx) = open("home", reduce_motion, cx);
            assert!(read(&nav, cx, |s| s.scroll.max_offset().y > px(0.)), "the menu scrolls");
            for page in ["g9-4", "g1-2", "g11-5", "settings", "g4-0", "home"] {
                go(&nav, page, cx);
                frames(if reduce_motion { 0 } else { 700 }, cx);
                assert!(page == "settings" || in_view(&nav, page, cx), "{page}");
                read(&nav, cx, |s| assert!(s.glide.is_none() && s.scrolling.is_none(), "{page} settled"));
            }
            assert!(read(&nav, cx, |s| ["g9", "g1", "g11", "g4"].iter().all(|g| s.expanded.contains(*g))));
        }
    }

    #[gpui_kit::test]
    fn the_first_page_is_in_view(cx: &mut TestAppContext) {
        let (nav, cx) = open("g10-3", false, cx);
        assert!(in_view(&nav, "g10-3", cx));
    }

    #[gpui_kit::test]
    fn the_indicator_lands_on_the_row_from_wherever_it_is(cx: &mut TestAppContext) {
        let (nav, cx) = open("home", false, cx);
        let y = |s: &NavState| s.glide.map(|g| (g.y.value(Instant::now()), g.y.to));
        go(&nav, "g3-2", cx);
        frames(40, cx);
        let (was, _) = read(&nav, cx, y).expect("on its way");
        go(&nav, "g9-1", cx);
        cx.run_until_parked();
        let (now, to) = read(&nav, cx, y).expect("still on its way");
        assert!((now - was).abs() < 150., "it carries on from {was}, not {now}");
        frames(700, cx);
        let top = read(&nav, cx, |s| s.tops["g9-1"].0);
        assert!((top - to).abs() < 1., "aimed at {to}, the row is at {top}");
    }

    #[gpui_kit::test]
    fn scrolling_by_hand_stops_the_reveal(cx: &mut TestAppContext) {
        let (nav, cx) = open("home", false, cx);
        go(&nav, "g9-4", cx);
        frames(20, cx);
        read(&nav, cx, |s| s.scroll.set_offset(point(px(0.), px(-3.))));
        frames(500, cx);
        assert_eq!(read(&nav, cx, |s| s.scroll.offset().y), px(-3.));
    }

    #[gpui_kit::test]
    fn a_clicked_row_leaves_the_menu_where_it_is(cx: &mut TestAppContext) {
        let (nav, cx) = open("home", false, cx);
        go(&nav, "g5-1", cx);
        frames(700, cx);
        let (at, y) = read(&nav, cx, |s| {
            let first = s.tops.iter().filter(|(id, _)| id.starts_with("g5-")).map(|(_, t)| t.0).fold(f32::MAX, f32::min);
            (s.scroll.offset().y, first)
        });
        let top = read(&nav, cx, |s| s.list_origin[0]);
        cx.simulate_click(point(px(100.), px(top + y + 8.)), Default::default());
        frames(700, cx);
        assert_eq!(nav.read_with(cx, |n, _| n.page.clone()), "g5-0");
        assert_eq!(read(&nav, cx, |s| s.scroll.offset().y), at);
    }
}
