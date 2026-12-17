use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use web_time::Instant;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Bounds, ElementId, Entity, FontWeight, InteractiveElement as _, IntoElement, ParentElement,
    Pixels, RenderOnce, SharedString, StatefulInteractiveElement as _, Styled, Window, canvas, div, point, px,
};

use crate::ActiveWinUiTheme as _;
use crate::flyout::{self, AnyFlyout, Flyout};
use crate::{ScrollViewer, tool_tip};
use crate::tokens::keys;
use crate::visual::{CommonState, Ease, ScalarTrack, VisualState, motion_ms, track_pointer};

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

        if !state.read(cx).seeded {
            let mut open = HashSet::new();
            if let Some(sel) = &self.selected {
                collect_ancestors(&self.menu, sel, &mut open);
                collect_ancestors(&self.footer, sel, &mut open);
            }
            state.update(cx, |s, _| {
                s.expanded = open;
                s.seeded = true;
            });
        }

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
        state.update(cx, |s, _| {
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
        let theme = cx.winui();
        let dim = theme.number(keys::NAVIGATION_VIEW_SELECTION_INDICATOR_HEIGHT);
        let pane_top = state.read(cx).pane_top;
        let mut stretch = None;
        let row_indicator = match &state.read(cx).anim {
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
                        stretch = Slide { from, to, t: anim.t(now) }.frame(dim).map(|f| (*depth, f, list));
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
        let stretch_bar = |depth: usize, top: f32, height: f32| {
            div()
                .absolute()
                .left(margin_l + px(depth as f32 * INDENT))
                .top(px(top))
                .w(px(ind_w))
                .h(px(height))
                .rounded(px(ind_r))
                .bg(ind_c)
        };
        let in_list = |index: usize| {
            stretch.and_then(|(depth, (top, height), list)| (list == Some(index)).then(|| stretch_bar(depth, top, height)))
        };
        let stretch = stretch.and_then(|(depth, (top, height), list)| list.is_none().then(|| stretch_bar(depth, top, height)));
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
                move |bounds: Bounds<Pixels>, _, cx| {
                    let h = bounds.size.height.as_f32();
                    if state.read(cx).menu_viewport != h {
                        state.update(cx, |s, _| s.menu_viewport = h);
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
                        window.refresh();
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
                            .child(ScrollViewer::new("winui-nav-menu").size_full().child(menu)),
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
                let is_expanded = ctx.open && ctx.state.read(cx).expanded.contains(id);
                let shown = match ctx.state.read(cx).fold.get(id) {
                    Some(track) if ctx.open && !track.done(ctx.now) => {
                        window.request_animation_frame();
                        track.value(ctx.now)
                    }
                    _ => if is_expanded { 1. } else { 0. },
                };
                out.push(render_row(id, label, icon.as_ref(), *gear, badge.as_deref(), children, shown, depth, list, ctx, window, cx));
                if shown >= 1. {
                    out.extend(render_items(children, depth + 1, list, ctx, window, cx));
                } else if shown > 0. {
                    // the rows slide down from under their parent, as Expander's content does
                    let full = rows_height(children, &ctx.state.read(cx).expanded, cx);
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

// the laid-out height of `items`, for folding them open before they have been measured
fn rows_height(items: &[NavItem], expanded: &HashSet<SharedString>, cx: &App) -> f32 {
    let theme = cx.winui();
    let [_, mt, _, mb] = theme.edges(keys::NAVIGATION_VIEW_ITEM_BUTTON_MARGIN);
    let row = theme.number(keys::NAVIGATION_VIEW_ITEM_ON_LEFT_MIN_HEIGHT) + (mt + mb).as_f32();
    let [_, st, _, sb] = theme.edges(keys::NAVIGATION_VIEW_ITEM_SEPARATOR_MARGIN);
    let sep = theme.number(keys::NAVIGATION_VIEW_ITEM_SEPARATOR_HEIGHT) + (st + sb).as_f32();
    items
        .iter()
        .map(|item| match &item.kind {
            NavKind::Item { id, children, .. } => {
                row + if expanded.contains(id) { rows_height(children, expanded, cx) } else { 0. }
            }
            NavKind::Header(_) => HEADER_HEIGHT,
            NavKind::Separator => sep,
        })
        .sum()
}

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

    let (expand_ms, collapse_ms) = (motion_ms(EXPAND_MS, cx), motion_ms(COLLAPSE_MS, cx));
    let click = {
        let state = ctx.state.clone();
        let on_select = ctx.on_select.clone();
        let id = id.clone();
        let flyout_state = flyout_state.clone();
        move |_: &gpui_kit::ClickEvent, window: &mut Window, cx: &mut App| {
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
                let now = Instant::now();
                state.update(cx, |s, cx| {
                    let open = !s.expanded.remove(&id);
                    if open {
                        s.expanded.insert(id.clone());
                    }
                    let from = s.fold.get(&id).map_or(if open { 0. } else { 1. }, |t| t.value(now));
                    let (to, ms, ease) = if open { (1., expand_ms, EXPAND_EASE) } else { (0., collapse_ms, COLLAPSE_EASE) };
                    s.fold.insert(
                        id.clone(),
                        ScalarTrack { from, to, start: now, duration: Duration::from_millis(ms as u64), ease },
                    );
                    cx.notify();
                });
                window.refresh();
            } else if let Some(handler) = &on_select {
                handler(&id, window, cx);
            }
        }
    };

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
                    .mr(px(14.))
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
                                .w(px(40.))
                                .mr(chev_r)
                                .flex()
                                .justify_center()
                                .child(crate::visual::chevron(shown, px(chevron_size), fg)),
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
            .on_click(click),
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
