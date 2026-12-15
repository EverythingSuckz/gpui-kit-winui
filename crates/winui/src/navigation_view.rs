use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Bounds, ElementId, Entity, FontWeight, InteractiveElement as _, IntoElement, ParentElement,
    Pixels, RenderOnce, SharedString, StatefulInteractiveElement as _, Styled, Window, canvas, div, px,
};

use crate::ActiveWinUiTheme as _;
use crate::ScrollViewer;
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
// NavigationViewItemBase::c_itemIndentation
const INDENT: f32 = 31.;
const HEADER_HEIGHT: f32 = 40.;

/// An entry in a [`NavigationView`] pane.
pub struct NavItem {
    kind: NavKind,
}

enum NavKind {
    Item { id: SharedString, label: SharedString, icon: Option<SharedString>, children: Vec<NavItem> },
    Header(SharedString),
    Separator,
}

impl NavItem {
    /// A selectable item. `id` is what [`NavigationView::on_select`] reports.
    pub fn item(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self { kind: NavKind::Item { id: id.into(), label: label.into(), icon: None, children: Vec::new() } }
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

    /// Nested items; clicking the parent expands or collapses them.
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
    pane_open: Option<bool>,
    pane: Option<ScalarTrack>,
    shown: Option<SharedString>,
    slide: Option<Slide>,
    tops: HashMap<SharedString, (usize, f32)>,
    list_origin: [f32; 2],
    menu_height: f32,
    menu_viewport: f32,
    mode: Option<NavDisplayMode>,
    // the view's own width: Auto mode follows it, as NavigationView::OnSizeChanged does
    width: Option<f32>,
}

struct Slide {
    list: usize,
    from: f32,
    to: f32,
    start: Instant,
    duration: Duration,
}

impl Slide {
    /// Top and height of the indicator now, or None once it has landed.
    fn frame(&self, now: Instant, dim: f32) -> Option<(f32, f32)> {
        let t = now.saturating_duration_since(self.start).as_secs_f32() / self.duration.as_secs_f32().max(1e-6);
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

struct Ctx {
    nav: ElementId,
    state: Entity<NavState>,
    on_select: Option<SelectHandler>,
    target: Option<SharedString>,
    sliding: bool,
    open: bool,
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
        let mode = NavDisplayMode::for_width(width);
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
        // a new mode resets the pane, as WinUI does on crossing a threshold
        let mut pane_open = self.pane_open;
        let last_mode = state.read(cx).mode;
        if last_mode != Some(mode) {
            state.update(cx, |s, _| {
                s.mode = Some(mode);
                s.pane = None;
                s.pane_open = None;
            });
            if last_mode.is_some() {
                pane_open = !overlay;
                if pane_open != self.pane_open {
                    notify_pane(pane_open, window, cx);
                }
            }
        }
        state.update(cx, |s, _| {
            if let Some(was) = s.pane_open
                && was != pane_open
            {
                let from = s.pane.as_ref().map_or(if was { open_len } else { compact_len }, |t| t.value(now));
                let (to, ms) = if pane_open { (open_len, open_ms) } else { (compact_len, close_ms) };
                s.pane = Some(ScalarTrack {
                    from,
                    to,
                    start: now,
                    duration: Duration::from_millis(ms as u64),
                    ease: PANE_EASE,
                });
            }
            s.pane_open = Some(pane_open);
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

        // the indicator sits on the selected item, or on the nearest ancestor
        // whose children are folded away
        let expanded = state.read(cx).expanded.clone();
        let target = self.selected.as_ref().and_then(|sel| {
            visible_target(&self.menu, sel, &expanded, pane_open).or_else(|| visible_target(&self.footer, sel, &expanded, pane_open))
        });
        let indicator_ms = motion_ms(INDICATOR_MS, cx);
        state.update(cx, |s, _| {
            if s.shown != target {
                if let (Some(old), Some(new)) = (&s.shown, &target)
                    && let (Some(&(la, a)), Some(&(lb, b))) = (s.tops.get(old), s.tops.get(new))
                    && la == lb
                    && indicator_ms > 0
                {
                    s.slide = Some(Slide {
                        list: la,
                        from: a,
                        to: b,
                        start: now,
                        duration: Duration::from_millis(indicator_ms as u64),
                    });
                } else {
                    s.slide = None;
                }
                s.shown = target.clone();
            }
        });
        let theme = cx.winui();
        let dim = theme.number(keys::NAVIGATION_VIEW_SELECTION_INDICATOR_HEIGHT);
        let slide_frame = state.read(cx).slide.as_ref().and_then(|sl| sl.frame(now, dim).map(|f| (sl.list, f)));
        if slide_frame.is_some() {
            window.request_animation_frame();
        }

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
            sliding: slide_frame.is_some(),
            open: pane_open,
        };
        let [margin_l, ..] = theme.edges(keys::NAVIGATION_VIEW_ITEM_BUTTON_MARGIN);
        let ind_w = theme.number(keys::NAVIGATION_VIEW_SELECTION_INDICATOR_WIDTH);
        let ind_r = theme.number(keys::NAVIGATION_VIEW_SELECTION_INDICATOR_RADIUS);
        let ind_c = theme.color(keys::NAVIGATION_VIEW_SELECTION_INDICATOR_FOREGROUND);
        let [_, pane_pad_t, _, pane_pad_b] = theme.edges(keys::NAVIGATION_VIEW_PANE_CONTENT_GRID_MARGIN);
        let indicator = move |list: usize| {
            slide_frame.filter(|(l, _)| *l == list).map(|(_, (top, height))| {
                div().absolute().left(margin_l).top(px(top)).w(px(ind_w)).h(px(height)).rounded(px(ind_r)).bg(ind_c)
            })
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
                .children(indicator(index))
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
        let pane_bg = if overlay && pane_w > compact_len + 0.5 {
            theme.color(keys::NAVIGATION_VIEW_DEFAULT_PANE_BACKGROUND)
        } else {
            theme.color(keys::NAVIGATION_VIEW_EXPANDED_PANE_BACKGROUND)
        };
        let pane_stroke = theme.color(keys::SURFACE_STROKE_COLOR_FLYOUT_BRUSH);
        let pane = div()
                    .flex_none()
                    .w(px(pane_w))
                    .h_full()
                    .overflow_hidden()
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
                    .children(footer.map(|f| div().w(px(open_len)).flex_none().child(f)));
        let opened = overlay && pane_w > compact_len + 0.5;
        let pane = if overlay {
            div().flex_none().w(px(compact_len)).h_full().relative().child(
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
    }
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
            NavKind::Item { id, label, icon, children } => {
                let is_expanded = ctx.open && ctx.state.read(cx).expanded.contains(id);
                out.push(render_row(id, label, icon.as_ref(), !children.is_empty(), is_expanded, depth, list, ctx, window, cx));
                if is_expanded {
                    out.extend(render_items(children, depth + 1, list, ctx, window, cx));
                }
            }
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn render_row(
    id: &SharedString,
    label: &SharedString,
    icon: Option<&SharedString>,
    has_children: bool,
    expanded: bool,
    depth: usize,
    list: usize,
    ctx: &Ctx,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let row_id = ElementId::NamedChild(Arc::new(ctx.nav.clone()), id.clone());
    let visual = VisualState::of(&row_id, window, cx);
    let common = visual.read(cx).common(false);
    let selected = ctx.target.as_ref() == Some(id);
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
    // IconCollapsed shrinks the column to 8
    let icon_w = if icon.is_some() { theme.number(keys::NAVIGATION_VIEW_COMPACT_PANE_LENGTH) - 8. } else { 8. };
    let icon_h = theme.number(keys::NAVIGATION_VIEW_ITEM_ON_LEFT_ICON_BOX_HEIGHT);
    let ind_w = theme.number(keys::NAVIGATION_VIEW_SELECTION_INDICATOR_WIDTH);
    let ind_h = theme.number(keys::NAVIGATION_VIEW_SELECTION_INDICATOR_HEIGHT);
    let chevron_size = theme.number(keys::NAVIGATION_VIEW_ITEM_EXPANDED_GLYPH_FONT_SIZE);
    let symbol = theme.symbol_font();

    let measure = {
        let state = ctx.state.clone();
        let id = id.clone();
        canvas(
            move |bounds: Bounds<Pixels>, _, cx| {
                let s = state.read(cx);
                let top = bounds.origin.y.as_f32() - s.list_origin[list] + (bounds.size.height.as_f32() - ind_h) / 2.;
                if s.tops.get(&id) != Some(&(list, top)) {
                    state.update(cx, |s, _| {
                        s.tops.insert(id, (list, top));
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
        move |_: &gpui_kit::ClickEvent, window: &mut Window, cx: &mut App| {
            if has_children {
                state.update(cx, |s, cx| {
                    if !s.expanded.remove(&id) {
                        s.expanded.insert(id.clone());
                    }
                    cx.notify();
                });
                window.refresh();
            } else if let Some(handler) = &on_select {
                handler(&id, window, cx);
            }
        }
    };

    track_pointer(
        div()
            .id(row_id)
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
            .when(selected && !ctx.sliding, |this| {
                this.child(
                    div()
                        .absolute()
                        .left(ml)
                        .top(px((min_h - ind_h) / 2.) + mt)
                        .w(px(ind_w))
                        .h(px(ind_h))
                        .rounded(px(theme.number(keys::NAVIGATION_VIEW_SELECTION_INDICATOR_RADIUS)))
                        .bg(theme.color(keys::NAVIGATION_VIEW_SELECTION_INDICATOR_FOREGROUND)),
                )
            })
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
                            .children(icon.cloned()),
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
                    .when(has_children, |this| {
                        this.child(
                            div()
                                .flex_none()
                                .w(px(40.))
                                .mr(chev_r)
                                .flex()
                                .justify_center()
                                .font_family(symbol.clone())
                                .text_size(px(chevron_size))
                                .line_height(px(chevron_size))
                                .child(if expanded { "\u{e70e}" } else { "\u{e70d}" }),
                        )
                    }),
            )
            .on_click(click),
        &visual,
    )
    .into_any_element()
}
