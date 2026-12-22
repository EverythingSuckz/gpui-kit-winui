//! TabView: a strip of tabs, the selected one joined to the content under it.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use web_time::Instant;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Bounds, ElementId, Entity, FocusHandle, FontWeight, Hsla, Image, InteractiveElement as _, IntoElement,
    KeyDownEvent, MouseButton, ParentElement as _, PathBuilder, Pixels, Refineable as _, RenderOnce, ScrollEvent, SharedString,
    StatefulInteractiveElement as _, StyleRefinement, Styled, Window, canvas, div, img, point, px,
};

use crate::templates::{CONTROL, Look, Template, styles};
use crate::tokens::keys;
use crate::visual::{CommonState, Ease, ScalarTrack, VisualState, focus_rect, motion_ms, track_pointer};
use crate::{ActiveWinUiTheme as _, MenuFlyout, tool_tip};

// TabView.cpp's c_scrollAmount
const SCROLL_AMOUNT: f32 = 50.;
// TabViewItem.h's c_targetRectWidthIncrement, for bringing a tab into view
const BRING_EXTRA: f32 = 2.;
// the scroll RepeatButtons' Delay and Interval in TabScrollViewerStyle
const REPEAT_DELAY: Duration = Duration::from_millis(50);
const REPEAT_INTERVAL: Duration = Duration::from_millis(100);
// TabScrollViewerStyle's ScrollContentPresenter Padding and LeftContentColumn's MinWidth
const PRESENTER_PADDING: f32 = 1.;
const LEFT_MIN: f32 = 2.;
// the ItemsPresenter's Header and Footer grids, and their lines next to the selected tab
const END_WIDTH: f32 = 4.;
const END_SHORT: f32 = 2.;
// the BottomBorderLine margin beside the selected tab
const LINE_GAP: f32 = 2.;
// the RadiusRenderArc paths and the geometry's outward corners
const FLARE: f32 = 4.;
// theme transitions (add, delete, reorder) and the scroll view change
const MOVE_MS: u32 = 250;
const MOVE_EASE: Ease = Ease::Bezier([0.1, 0.9, 0.2, 1.]);
// AddDeleteThemeTransition, timed from WinUI Gallery's frames: a new tab fades in
// once the others have made room; the others wait for a closed one to fade out
const ADD_SHIFT_MS: u32 = 400;
const ADD_DELAY_MS: u32 = 500;
const ADD_FADE_MS: u32 = 300;
const CLOSE_FADE_MS: u32 = 117;
const CLOSE_SCALE: f32 = 0.9;
const CLOSE_DELAY_MS: u32 = 233;
const CLOSE_SHIFT_MS: u32 = 333;
// the wheel moves this share of the viewport per line, as ScrollViewer does
const VIEWPORT_PER_LINE: f32 = 0.05;
// TabViewCloseButtonTooltipWithKA and the other resw strings
const CLOSE_TOOLTIP: &str = "Close tab (Ctrl+F4)";
const ADD_TOOLTIP: &str = "Add new tab";
const BACK_TOOLTIP: &str = "Scroll tab list backward";
const FORWARD_TOOLTIP: &str = "Scroll tab list forward";
const CLOSE_GLYPH: &str = "\u{e711}";
const ADD_GLYPH: &str = "\u{e710}";
const BACK_GLYPH: &str = "\u{edd9}";
const FORWARD_GLYPH: &str = "\u{edda}";

type ContentBuilder = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;
type IndexHandler = Rc<dyn Fn(&usize, &mut Window, &mut App)>;
type Handler = Rc<dyn Fn(&mut Window, &mut App)>;
type ReorderHandler = Rc<dyn Fn(usize, usize, &mut Window, &mut App)>;
type FlyoutBuilder = Rc<dyn Fn(usize) -> Option<MenuFlyout>>;

/// `TabViewWidthMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabViewWidthMode {
    #[default]
    Equal,
    SizeToContent,
    Compact,
}

/// `TabViewCloseButtonOverlayMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabViewCloseButtonOverlayMode {
    #[default]
    Auto,
    OnPointerOver,
    Always,
}

#[derive(Clone)]
enum TabIcon {
    Glyph(SharedString),
    Image(Arc<Image>),
}

/// One tab of a [`TabView`].
pub struct TabViewItem {
    key: SharedString,
    header: SharedString,
    icon: Option<TabIcon>,
    closable: bool,
    content: Option<ContentBuilder>,
}

impl TabViewItem {
    /// `key` tells the tab apart from the others as they are added, closed and moved.
    pub fn new(key: impl Into<SharedString>, header: impl Into<SharedString>) -> Self {
        Self { key: key.into(), header: header.into(), icon: None, closable: true, content: None }
    }

    /// A `SymbolIconSource` or `FontIconSource`: a symbol font glyph.
    pub fn icon(mut self, glyph: impl Into<SharedString>) -> Self {
        self.icon = Some(TabIcon::Glyph(glyph.into()));
        self
    }

    /// A `BitmapIconSource` with `ShowAsMonochrome="False"`.
    pub fn icon_image(mut self, image: Arc<Image>) -> Self {
        self.icon = Some(TabIcon::Image(image));
        self
    }

    /// `IsClosable`.
    pub fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }

    /// What shows under the strip while this tab is selected; only then is it built.
    pub fn content<E: IntoElement>(mut self, content: impl Fn(&mut Window, &mut App) -> E + 'static) -> Self {
        self.content = Some(Rc::new(move |window, cx| content(window, cx).into_any_element()));
        self
    }
}

/// The selected index after the tab at `closed` is removed, leaving `remaining`
/// tabs: the selected tab stays selected, or the one that took its place.
pub fn tab_selection_after_close(selected: usize, closed: usize, remaining: usize) -> Option<usize> {
    let selected = if closed < selected { selected - 1 } else { selected };
    remaining.checked_sub(1).map(|last| selected.min(last))
}

/// A WinUI 3 TabView. The tabs and the selection are held by the caller.
#[derive(IntoElement)]
pub struct TabView {
    id: ElementId,
    items: Vec<TabViewItem>,
    selected: Option<usize>,
    width_mode: TabViewWidthMode,
    overlay_mode: TabViewCloseButtonOverlayMode,
    add_button: bool,
    can_reorder: bool,
    header: Option<AnyElement>,
    footer: Option<AnyElement>,
    footer_right: bool,
    background: Option<Hsla>,
    on_selection_change: Option<IndexHandler>,
    on_add: Option<Handler>,
    on_close: Option<IndexHandler>,
    on_reorder: Option<ReorderHandler>,
    context_flyout: Option<FlyoutBuilder>,
    style: StyleRefinement,
}

impl TabView {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            items: Vec::new(),
            selected: None,
            width_mode: TabViewWidthMode::default(),
            overlay_mode: TabViewCloseButtonOverlayMode::default(),
            add_button: true,
            can_reorder: true,
            header: None,
            footer: None,
            footer_right: false,
            background: None,
            on_selection_change: None,
            on_add: None,
            on_close: None,
            on_reorder: None,
            context_flyout: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn item(mut self, item: TabViewItem) -> Self {
        self.items.push(item);
        self
    }

    pub fn items(mut self, items: impl IntoIterator<Item = TabViewItem>) -> Self {
        self.items.extend(items);
        self
    }

    pub fn selected_index(mut self, index: Option<usize>) -> Self {
        self.selected = index;
        self
    }

    /// `SelectionChanged`: the index of the tab picked.
    pub fn on_selection_change(mut self, handler: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_selection_change = Some(Rc::new(handler));
        self
    }

    pub fn tab_width_mode(mut self, mode: TabViewWidthMode) -> Self {
        self.width_mode = mode;
        self
    }

    pub fn close_button_overlay_mode(mut self, mode: TabViewCloseButtonOverlayMode) -> Self {
        self.overlay_mode = mode;
        self
    }

    /// `IsAddTabButtonVisible`.
    pub fn add_button_visible(mut self, visible: bool) -> Self {
        self.add_button = visible;
        self
    }

    /// `AddTabButtonClick`.
    pub fn on_add_tab(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_add = Some(Rc::new(handler));
        self
    }

    /// `TabCloseRequested`: remove the tab to close it, and move the selection
    /// with [`tab_selection_after_close`].
    pub fn on_close_requested(mut self, handler: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(handler));
        self
    }

    /// `CanReorderTabs`, on by default. Tabs only drag with an [`Self::on_reorder`] handler.
    pub fn can_reorder_tabs(mut self, can: bool) -> Self {
        self.can_reorder = can;
        self
    }

    /// The reorder to apply: the tab at `from` goes to `to` (counted without it).
    pub fn on_reorder(mut self, handler: impl Fn(usize, usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_reorder = Some(Rc::new(handler));
        self
    }

    pub fn tab_strip_header(mut self, header: impl IntoElement) -> Self {
        self.header = Some(header.into_any_element());
        self
    }

    pub fn tab_strip_footer(mut self, footer: impl IntoElement) -> Self {
        self.footer = Some(footer.into_any_element());
        self
    }

    /// The footer content's `HorizontalAlignment="Right"`.
    pub fn tab_strip_footer_right(mut self, right: bool) -> Self {
        self.footer_right = right;
        self
    }

    /// The `TabViewBackground` resource of this TabView.
    pub fn strip_background(mut self, color: Hsla) -> Self {
        self.background = Some(color);
        self
    }

    /// Each tab's `ContextFlyout`, opened by a right click; `None` shows nothing.
    pub fn context_flyout(mut self, menu: impl Fn(usize) -> Option<MenuFlyout> + 'static) -> Self {
        self.context_flyout = Some(Rc::new(menu));
        self
    }
}

impl Styled for TabView {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// What keyboard focus is on inside the strip.
#[derive(Clone, Copy, Default, PartialEq)]
enum Target {
    #[default]
    None,
    Tab(usize),
    Close(usize),
    Add,
}

struct TabState {
    strip_focus: FocusHandle,
    root_focus: FocusHandle,
    was_focused: bool,
    target: Target,
    // measured
    strip: f32,
    header: f32,
    add: f32,
    footer: f32,
    row: Bounds<Pixels>,
    viewport: f32,
    available: f32,
    /// Each tab's left edge in the row, and width.
    tabs: HashMap<SharedString, (f32, f32)>,
    // TabWidthMode.Equal
    width: Option<f32>,
    keys: Vec<SharedString>,
    pointer_in_strip: bool,
    /// Widths wait for the pointer to leave the strip (m_updateTabWidthOnPointerLeave).
    pending: bool,
    force: bool,
    overflow: bool,
    // scrolling
    offset: f32,
    glide: Option<ScalarTrack>,
    brought: Option<(SharedString, f32, f32, f32)>,
    selected: Option<SharedString>,
    // animations
    shifts: HashMap<SharedString, ScalarTrack>,
    appear: HashMap<SharedString, Instant>,
    /// What each tab showed last, for its ghost.
    shown: Vec<Ghost>,
    ghosts: Vec<Ghost>,
    // pointer
    dragging: Option<usize>,
    over: Option<usize>,
    middle: Option<SharedString>,
    press: u64,
}

/// A closed tab, fading out where it was.
#[derive(Clone)]
struct Ghost {
    icon: Option<TabIcon>,
    header: SharedString,
    closable: bool,
    selected: bool,
    x: f32,
    width: f32,
    start: Instant,
}

impl TabState {
    fn new(cx: &mut App) -> Self {
        Self {
            strip_focus: cx.focus_handle(),
            root_focus: cx.focus_handle(),
            was_focused: false,
            target: Target::None,
            strip: 0.,
            header: 0.,
            add: 0.,
            footer: 0.,
            row: Bounds::default(),
            viewport: 0.,
            available: 0.,
            tabs: HashMap::new(),
            width: None,
            keys: Vec::new(),
            pointer_in_strip: false,
            pending: false,
            force: false,
            overflow: false,
            offset: 0.,
            glide: None,
            brought: None,
            selected: None,
            shifts: HashMap::new(),
            appear: HashMap::new(),
            shown: Vec::new(),
            ghosts: Vec::new(),
            dragging: None,
            over: None,
            middle: None,
            press: 0,
        }
    }

    fn scroll_to(&mut self, to: f32, ms: u32) {
        let now = Instant::now();
        let from = self.glide.map_or(self.offset, |g| g.value(now));
        self.glide = Some(ScalarTrack { from, to, start: now, duration: Duration::from_millis(ms as u64), ease: MOVE_EASE });
    }

    fn scroll_target(&self) -> f32 {
        self.glide.map_or(self.offset, |g| g.to)
    }

    fn max_offset(&self) -> f32 {
        if self.overflow { (self.row.size.width.as_f32() - self.viewport).max(0.) } else { 0. }
    }

    /// `StartBringTabIntoView` for the selected tab, once it or the view has changed.
    fn bring_into_view(&mut self, ms: u32) -> bool {
        if self.pending || !self.overflow || self.viewport <= 0. {
            return false;
        }
        let Some(key) = self.selected.clone() else {
            return false;
        };
        let Some(&(x, w)) = self.tabs.get(&key) else {
            return false;
        };
        let seen = (key, x, w, self.viewport);
        if self.brought.as_ref() == Some(&seen) {
            return false;
        }
        self.brought = Some(seen);
        let at = self.scroll_target();
        let to = if x < at {
            x
        } else if x + w + BRING_EXTRA > at + self.viewport {
            x + w + BRING_EXTRA - self.viewport
        } else {
            return false;
        };
        self.scroll_to(to.clamp(0., self.max_offset()), ms);
        true
    }
}

/// Redraws after this frame: a measurement changed what the strip should show.
fn redraw(window: &mut Window, cx: &mut App) {
    let view = window.current_view();
    window.defer(cx, move |_, cx| cx.notify(view));
}

/// Reports the parent's bounds to `store`, redrawing when it says they changed something.
fn probe(state: &Entity<TabState>, store: impl FnOnce(&mut TabState, Bounds<Pixels>) -> bool + 'static) -> AnyElement {
    let state = state.clone();
    canvas(
        move |bounds, window, cx| {
            if state.update(cx, |s, _| store(s, bounds)) {
                redraw(window, cx);
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

fn set(slot: &mut f32, value: f32) -> bool {
    let changed = (*slot - value).abs() > 0.01;
    *slot = value;
    changed
}

/// The `ContentPresenter` colours of one of the TabView button styles in `common` state.
fn button_colors(style: &str, common: CommonState, cx: &App) -> (Look<'static>, Hsla, Hsla) {
    let template = Template::get(style).expect("tab view button template");
    let look = Look::new(template, &[common.name()], None, cx);
    let background = match common {
        CommonState::Normal => look.color(CONTROL, "Background"),
        _ => look.color("ContentPresenter", "Background"),
    };
    let foreground = match common {
        CommonState::Normal => look.color(CONTROL, "Foreground"),
        _ => look.color("ContentPresenter", "Foreground"),
    };
    (look, background, foreground)
}

fn glyph_box(look: &Look, glyph: &'static str, background: Hsla, foreground: Hsla, cx: &App) -> gpui_kit::Div {
    let size = look.px(CONTROL, "FontSize");
    div()
        .relative()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .w(look.px(CONTROL, "Width"))
        .h(look.px(CONTROL, "Height"))
        .rounded(look.px(CONTROL, "CornerRadius"))
        .bg(background)
        .text_color(foreground)
        .font_family(cx.winui().symbol_font())
        .text_size(size)
        .line_height(size)
        .child(glyph)
}

/// A scroll RepeatButton: scrolls on press, then again while held.
fn scroll_button(
    id: ElementId,
    forward: bool,
    disabled: bool,
    state: &Entity<TabState>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let visual = VisualState::of(&id, window, cx);
    let common = visual.read(cx).common(disabled);
    let (look, background, foreground) = button_colors(styles::TAB_VIEW_SCROLL_BUTTON_STYLE, common, cx);
    let glyph = if forward { FORWARD_GLYPH } else { BACK_GLYPH };
    let button =
        glyph_box(&look, glyph, background, foreground, cx).id(id).tooltip(tool_tip(if forward { FORWARD_TOOLTIP } else { BACK_TOOLTIP }));
    let ms = motion_ms(MOVE_MS, cx);
    let step = move |s: &mut TabState| {
        let delta = if forward { SCROLL_AMOUNT } else { -SCROLL_AMOUNT };
        let to = (s.scroll_target() + delta).clamp(0., s.max_offset());
        s.scroll_to(to, ms);
    };
    let button = track_pointer(button, &visual);
    if disabled {
        return button.into_any_element();
    }
    let press_state = state.clone();
    let release = state.clone();
    let release_out = state.clone();
    let pressed = visual.clone();
    button
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            let press = press_state.update(cx, |s, cx| {
                s.press += 1;
                step(s);
                cx.notify();
                s.press
            });
            window.refresh();
            let (state, pressed) = (press_state.downgrade(), pressed.downgrade());
            window
                .spawn(cx, async move |cx| {
                    cx.background_executor().timer(REPEAT_DELAY).await;
                    loop {
                        let go = cx.update(|window, cx| {
                            let (Some(state), Some(pressed)) = (state.upgrade(), pressed.upgrade()) else {
                                return false;
                            };
                            if state.read(cx).press != press {
                                return false;
                            }
                            if pressed.read(cx).is_pressed() {
                                state.update(cx, |s, cx| {
                                    step(s);
                                    cx.notify();
                                });
                                window.refresh();
                            }
                            true
                        });
                        if !go.unwrap_or(false) {
                            break;
                        }
                        cx.background_executor().timer(REPEAT_INTERVAL).await;
                    }
                })
                .detach();
        })
        .on_mouse_up(MouseButton::Left, move |_, _, cx| release.update(cx, |s, _| s.press += 1))
        .on_mouse_up_out(MouseButton::Left, move |_, _, cx| release_out.update(cx, |s, _| s.press += 1))
        .into_any_element()
}

/// What one tab looks like in its current state.
struct TabLook {
    background: Hsla,
    foreground: Hsla,
    icon: Hsla,
    close_background: Hsla,
    close_foreground: Hsla,
    padding: [Pixels; 4],
    radius: Pixels,
    weight: FontWeight,
}

fn tab_look(common: CommonState, selected: bool, close: bool, compact: bool, cx: &App) -> (Look<'static>, TabLook) {
    let template = Template::get(styles::DEFAULT_TAB_VIEW_ITEM_STYLE).expect("tab view item template");
    let state = match (common, selected) {
        (CommonState::PointerOver, true) => "PointerOverSelected",
        (CommonState::Pressed, true) => "PressedSelected",
        (_, true) => "Selected",
        (common, false) => common.name(),
    };
    let width = if compact { "Compact" } else { "StandardWidth" };
    let close_state = if close { "CloseButtonVisible" } else { "CloseButtonCollapsed" };
    let look = Look::new(template, &[state, width, close_state], None, cx);
    let t = cx.winui();
    let resting = state == "Normal";
    let foreground = match resting {
        true => t.color(keys::TAB_VIEW_ITEM_HEADER_FOREGROUND),
        false => look.color("ContentPresenter", "Foreground"),
    };
    let icon = match resting {
        true => t.color(keys::TAB_VIEW_ITEM_ICON_FOREGROUND),
        false => look.color("IconControl", "Foreground"),
    };
    let (close_background, close_foreground) = match resting {
        true => (t.color(keys::TAB_VIEW_ITEM_HEADER_CLOSE_BUTTON_BACKGROUND), t.color(keys::TAB_VIEW_ITEM_HEADER_CLOSE_BUTTON_FOREGROUND)),
        false => (look.color("CloseButton", "Background"), look.color("CloseButton", "Foreground")),
    };
    let tab = TabLook {
        background: look.color("TabContainer", "Background"),
        foreground,
        icon,
        close_background,
        close_foreground,
        padding: look.edges("TabContainer", "Padding"),
        radius: look.px(CONTROL, "CornerRadius"),
        weight: if selected { FontWeight::SEMIBOLD } else { FontWeight::NORMAL },
    };
    (look, tab)
}

/// The icon and header, shared by the tab and its drag visual.
fn tab_content(icon: Option<&TabIcon>, header: &SharedString, look: &TabLook, compact: bool, scale: f32, cx: &App) -> Vec<AnyElement> {
    let t = cx.winui();
    let size = px(t.number(keys::TAB_VIEW_ITEM_HEADER_ICON_SIZE)) * scale;
    let [_, _, margin, _] = t.edges(keys::TAB_VIEW_ITEM_HEADER_ICON_MARGIN);
    let mut children = Vec::with_capacity(2);
    if let Some(icon) = icon {
        let element = match icon {
            TabIcon::Glyph(glyph) => div()
                .font_family(t.symbol_font())
                .text_size(size)
                .line_height(size)
                .text_color(look.icon)
                .child(glyph.clone())
                .into_any_element(),
            TabIcon::Image(image) => img(image.clone()).size(size).into_any_element(),
        };
        let margin = if compact { px(0.) } else { margin * scale };
        children.push(div().flex_none().size(size).mr(margin).flex().items_center().justify_center().child(element).into_any_element());
    }
    let text = div()
        .flex_auto()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_size(px(t.number(keys::TAB_VIEW_ITEM_HEADER_FONT_SIZE)) * scale)
        .line_height(px(16.) * scale)
        .font_weight(look.weight)
        .text_color(look.foreground)
        .when(!compact, |d| d.child(header.clone()));
    children.push(text.into_any_element());
    children
}

fn ghost(tab: &Ghost, now: Instant, height: f32, cx: &App) -> AnyElement {
    let t = now.saturating_duration_since(tab.start).as_secs_f32() * 1000. / CLOSE_FADE_MS as f32;
    let scale = 1. - (1. - CLOSE_SCALE) * MOVE_EASE.apply(t.min(1.));
    let (parts, look) = tab_look(CommonState::Normal, tab.selected, tab.closable, false, cx);
    let background = if tab.selected { parts.color("SelectedBackgroundPath", "Fill") } else { look.background };
    let [l, t_, r, b] = look.padding;
    let close = tab.closable.then(|| {
        let template = Template::get(styles::TAB_VIEW_CLOSE_BUTTON_STYLE).expect("tab view close button template");
        let button = Look::new(template, &[], None, cx);
        let [ml, _, _, _] = cx.winui().edges(keys::TAB_VIEW_ITEM_HEADER_CLOSE_MARGIN);
        let glyph = button.px(CONTROL, "FontSize") * scale;
        glyph_box(&button, CLOSE_GLYPH, look.close_background, look.close_foreground, cx)
            .ml(ml * scale)
            .w(button.px(CONTROL, "Width") * scale)
            .h(button.px(CONTROL, "Height") * scale)
            .text_size(glyph)
            .line_height(glyph)
    });
    div()
        .absolute()
        .left(px(tab.x + tab.width * (1. - scale) / 2.))
        .top(px(height * (1. - scale) / 2.))
        .w(px(tab.width * scale))
        .h(px(height * scale))
        .flex()
        .items_center()
        .pl((l + px(1.)) * scale)
        .pt((t_ + px(1.)) * scale)
        .pr((r + px(1.)) * scale)
        .pb((b + px(1.)) * scale)
        .rounded_tl(look.radius)
        .rounded_tr(look.radius)
        .bg(background)
        .opacity((1. - t).max(0.))
        .children(tab_content(tab.icon.as_ref(), &tab.header, &look, false, scale, cx))
        .children(close)
        .into_any_element()
}

/// The drag payload; only its own TabView takes it.
#[derive(Clone)]
pub struct TabViewDrag {
    state: Entity<TabState>,
    index: usize,
}

/// The `TabDragVisualContainer` card under the pointer.
struct TabDragPreview {
    icon: Option<TabIcon>,
    header: SharedString,
    closable: bool,
    selected: bool,
    compact: bool,
    width: Pixels,
}

impl gpui_kit::Render for TabDragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        let (_, look) = tab_look(CommonState::Normal, self.selected, self.closable, self.compact, cx);
        let t = cx.winui();
        let [l, t_, r, b] = look.padding;
        let content = tab_content(self.icon.as_ref(), &self.header, &look, self.compact, 1., cx);
        let close = self.closable.then(|| {
            let template = Template::get(styles::TAB_VIEW_CLOSE_BUTTON_STYLE).expect("tab view close button template");
            let button = Look::new(template, &[], None, cx);
            let [ml, _, _, _] = t.edges(keys::TAB_VIEW_ITEM_HEADER_CLOSE_MARGIN);
            glyph_box(&button, CLOSE_GLYPH, look.close_background, look.close_foreground, cx).ml(ml)
        });
        div()
            // drag previews are their own root: nothing above sets the font
            .font_family(t.font_family.clone())
            .flex()
            .items_center()
            .w(self.width)
            .h(px(t.number(keys::TAB_VIEW_ITEM_MIN_HEIGHT)))
            .pl(l)
            .pt(t_)
            .pr(r)
            .pb(b)
            .rounded(look.radius)
            .bg(t.color(keys::TAB_VIEW_ITEM_HEADER_DRAG_BACKGROUND))
            .border_1()
            .border_color(t.color(keys::TAB_VIEW_BORDER_BRUSH))
            .opacity(t.number(keys::LIST_VIEW_ITEM_DRAG_THEME_OPACITY))
            .children(content)
            .children(close)
    }
}

/// The selected tab's outward-curving bottom corners (`UpdateTabGeometry`) and
/// the border arcs over them, outside the tab's own box.
fn paint_flares(tab: Bounds<Pixels>, fill: Hsla, stroke: Hsla, window: &mut Window) {
    let r = px(FLARE);
    let radii = point(r, r);
    let none = px(0.);
    let bottom = tab.bottom();
    for right in [false, true] {
        let edge = if right { tab.right() } else { tab.left() };
        // x is measured outwards from the tab's edge
        let at = |x: f32, y: f32| point(if right { edge + px(x) } else { edge - px(x) }, bottom - r + px(y));
        let mut shape = PathBuilder::fill();
        shape.move_to(at(0., 0.));
        shape.arc_to(radii, none, false, !right, at(FLARE, FLARE));
        shape.line_to(at(0., FLARE));
        shape.close();
        if let Ok(path) = shape.build() {
            window.paint_path(path, fill);
        }
        // RightRadiusRenderArc's data; the left one is its mirror
        let mut arc = PathBuilder::fill();
        arc.move_to(at(0., 0.));
        arc.cubic_bezier_to(at(1.35418, 3.), at(0., 1.19469), at(0.523755, 2.26706));
        arc.line_to(at(4., 3.));
        arc.cubic_bezier_to(at(1., 0.), at(2.34315, 3.), at(1., 1.65685));
        arc.close();
        if let Ok(path) = arc.build() {
            window.paint_path(path, stroke);
        }
    }
}

/// Where a drop at content position `x` puts the tab `from`, counted without it.
fn drop_slot(centers: &[f32], from: usize, x: f32) -> usize {
    centers.iter().enumerate().filter(|(i, c)| *i != from && **c < x).count()
}

impl RenderOnce for TabView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state_key = ElementId::NamedChild(Arc::new(self.id.clone()), "winui-tabs".into());
        let state = window.use_keyed_state(state_key, cx, |_, cx| TabState::new(cx));
        let now = Instant::now();
        let move_ms = motion_ms(MOVE_MS, cx);
        let animate = move_ms > 0;
        let child = |name: String| ElementId::NamedChild(Arc::new(self.id.clone()), name.into());

        let t = cx.winui();
        let [_, strip_pad, _, _] = t.edges(keys::TAB_VIEW_HEADER_PADDING);
        let item_height = t.number(keys::TAB_VIEW_ITEM_MIN_HEIGHT);
        let min_width = t.number(keys::TAB_VIEW_ITEM_MIN_WIDTH);
        let max_width = t.number(keys::TAB_VIEW_ITEM_MAX_WIDTH);
        let line = t.color(keys::TAB_VIEW_BORDER_BRUSH);
        let separator = t.color(keys::TAB_VIEW_ITEM_SEPARATOR);
        let [_, separator_top, _, separator_bottom] = t.edges(keys::TAB_VIEW_ITEM_SEPARATOR_MARGIN);
        let [close_margin, _, _, _] = t.edges(keys::TAB_VIEW_ITEM_HEADER_CLOSE_MARGIN);
        let [back_l, _, back_r, back_b] = t.edges(keys::TAB_VIEW_ITEM_LEFT_SCROLL_BUTTON_CONTAINER_PADDING);
        let [forward_l, _, forward_r, forward_b] = t.edges(keys::TAB_VIEW_ITEM_RIGHT_SCROLL_BUTTON_CONTAINER_PADDING);
        let scroll_width = t.number(keys::TAB_VIEW_ITEM_SCROLL_BUTTON_WIDTH);
        let [add_l, _, add_r, add_b] = t.edges(keys::TAB_VIEW_ITEM_ADD_BUTTON_CONTAINER_PADDING);
        let strip_background = self.background.unwrap_or_else(|| t.color(keys::TAB_VIEW_BACKGROUND));
        let font_family = t.font_family.clone();
        let back_width = back_l.as_f32() + scroll_width + back_r.as_f32();
        let forward_width = forward_l.as_f32() + scroll_width + forward_r.as_f32();

        let count = self.items.len();
        let selected = self.selected.filter(|i| *i < count);
        let keys_now: Vec<SharedString> = self.items.iter().map(|i| i.key.clone()).collect();
        let mode = self.width_mode;

        if !cx.has_active_drag() && state.read(cx).dragging.is_some() {
            state.update(cx, |s, _| {
                s.dragging = None;
                s.over = None;
                s.shifts.clear();
            });
        }

        // UpdateTabWidths and OnItemsChanged
        let (width, overflow) = state.update(cx, |s, _| {
            let first = s.keys.is_empty();
            let removed: Vec<usize> = (0..s.keys.len()).filter(|i| !keys_now.contains(&s.keys[*i])).collect();
            let added: Vec<SharedString> = keys_now.iter().filter(|k| !s.keys.contains(k)).cloned().collect();
            // where each tab is drawn now
            let drawn: HashMap<SharedString, f32> =
                s.tabs.iter().map(|(k, (x, _))| (k.clone(), x + s.shifts.get(k).map_or(0., |t| t.value(now)))).collect();
            let changed = !first && animate && !(added.is_empty() && removed.is_empty());
            if changed {
                for key in &added {
                    s.appear.insert(key.clone(), now);
                }
                for &at in &removed {
                    if let (Some(&(_, width)), Some(shown)) = (s.tabs.get(&s.keys[at]), s.shown.get(at)) {
                        s.ghosts.push(Ghost { x: drawn[&s.keys[at]], width, start: now, ..shown.clone() });
                    }
                }
            }
            let available = s.strip - s.header - s.add - s.footer;
            if available > 0. && count > 0 {
                let fill = |space: f32| ((space - 2. * END_WIDTH) / count as f32).clamp(min_width, max_width);
                let resized = (s.available - available).abs() > 0.5;
                if !removed.is_empty() && s.pointer_in_strip && !s.force {
                    s.pending = true;
                    // closing the last tab refills the space the tabs take now
                    if removed.first() == Some(&count)
                        && let Some(width) = s.width
                    {
                        let column =
                            if s.overflow { available - back_width - forward_width } else { width * s.keys.len() as f32 + 2. * END_WIDTH };
                        s.width = Some(fill(column));
                    }
                } else if !s.pending || !added.is_empty() || resized || s.force || s.width.is_none() {
                    s.pending = false;
                    s.width = Some(fill(available));
                }
                s.available = available;
            }
            s.force = false;
            s.tabs.retain(|k, _| keys_now.contains(k));
            if changed {
                let (delay, ms) = if removed.is_empty() { (0, ADD_SHIFT_MS) } else { (CLOSE_DELAY_MS, CLOSE_SHIFT_MS) };
                let mut x = END_WIDTH;
                for key in &keys_now {
                    let equal = s.width.filter(|_| mode == TabViewWidthMode::Equal);
                    // a new tab's own width isn't known until it is laid out
                    let Some(width) = equal.or(s.tabs.get(key).map(|t| t.1)) else {
                        break;
                    };
                    if let Some(from) = drawn.get(key) {
                        s.tabs.insert(key.clone(), (x, width));
                        let start = now + Duration::from_millis(delay as u64);
                        let duration = Duration::from_millis(ms as u64);
                        s.shifts.insert(key.clone(), ScalarTrack { from: from - x, to: 0., start, duration, ease: MOVE_EASE });
                    }
                    x += width;
                }
            }
            s.appear.retain(|k, _| keys_now.contains(k));
            s.shifts.retain(|k, _| keys_now.contains(k));
            s.keys = keys_now.clone();
            s.selected = selected.map(|i| keys_now[i].clone());
            let content = match mode {
                TabViewWidthMode::Equal => s.width.unwrap_or(0.) * count as f32 + 2. * END_WIDTH,
                _ => s.row.size.width.as_f32(),
            };
            s.overflow = available > 0. && (content > available + 0.5 || (mode == TabViewWidthMode::Equal && s.pending && s.overflow));
            (s.width.filter(|_| mode == TabViewWidthMode::Equal), s.overflow)
        });

        // scrolling
        let mut animating = false;
        let ghosts = state.update(cx, |s, _| {
            let fade = Duration::from_millis(CLOSE_FADE_MS as u64);
            s.ghosts.retain(|g| animate && now.saturating_duration_since(g.start) < fade);
            s.shown = self
                .items
                .iter()
                .enumerate()
                .map(|(i, item)| Ghost {
                    icon: item.icon.clone(),
                    header: item.header.clone(),
                    closable: item.closable,
                    selected: selected == Some(i),
                    x: 0.,
                    width: 0.,
                    start: now,
                })
                .collect();
            s.ghosts.clone()
        });
        animating |= !ghosts.is_empty();
        state.update(cx, |s, _| {
            s.viewport = s.strip - s.header - s.add - s.footer - back_width - forward_width - PRESENTER_PADDING;
            s.bring_into_view(move_ms);
            if let Some(glide) = s.glide {
                s.offset = glide.value(now);
                if glide.done(now) {
                    s.glide = None;
                } else {
                    animating = true;
                }
            }
            if !s.overflow {
                s.offset = 0.;
                s.glide = None;
            } else if s.row.size.width > px(0.) {
                s.offset = s.offset.clamp(0., s.max_offset().max(0.));
            }
        });

        let s = state.read(cx);
        let (strip_focus, root_focus) = (s.strip_focus.clone(), s.root_focus.clone());
        let (dragging, over, offset) = (s.dragging, s.over, s.offset);
        let (target, max_offset, at_target) = (s.target, s.max_offset(), s.scroll_target());
        let strip_width = s.strip;
        let footer_width = s.footer;
        let measured: Vec<(f32, f32)> = keys_now.iter().map(|k| s.tabs.get(k).copied().unwrap_or_default()).collect();
        let focused = strip_focus.is_focused(window);
        // TabNavigation="Once": focus arrives on the selected tab
        let target = match (focused && !s.was_focused && target == Target::None, target) {
            (true, _) => Target::Tab(selected.unwrap_or(0)),
            (false, Target::Tab(i)) => Target::Tab(i.min(count.saturating_sub(1))),
            (false, Target::Close(i)) => Target::Close(i.min(count.saturating_sub(1))),
            (false, other) => other,
        };
        state.update(cx, |s, _| {
            s.was_focused = focused;
            s.target = if focused { target } else { Target::None };
        });
        let show_focus = focused && window.last_input_was_keyboard();

        let ids: Vec<ElementId> = keys_now.iter().map(|k| child(format!("tab-{k}"))).collect();
        let visuals: Vec<Entity<VisualState>> = ids.iter().map(|id| VisualState::of(id, window, cx)).collect();
        let hovered: Option<usize> = visuals.iter().position(|v| v.read(cx).is_hovered());
        let selected_bounds: Rc<Cell<Option<Bounds<Pixels>>>> = Rc::default();
        let mut selected_fill = Hsla::transparent_black();
        let mut content = None;
        let mut close_visible = Vec::with_capacity(count);
        let mut closable = Vec::with_capacity(count);
        let mut cells = Vec::with_capacity(count);
        let drag_width = dragging.and_then(|i| measured.get(i)).map_or(0., |m| m.1);

        for (index, item) in self.items.into_iter().enumerate() {
            let TabViewItem { key, header, icon, closable: can_close, content: build } = item;
            let id = ids[index].clone();
            let visual = visuals[index].clone();
            let is_selected = selected == Some(index);
            let common = visual.read(cx).common(false);
            let close = can_close
                && (self.overlay_mode != TabViewCloseButtonOverlayMode::OnPointerOver || is_selected || common != CommonState::Normal);
            let compact = mode == TabViewWidthMode::Compact && !is_selected;
            close_visible.push(close);
            closable.push(can_close);
            if is_selected {
                content = build;
            }
            let (parts, look) = tab_look(common, is_selected, close, compact, cx);

            let mut close_hovered = false;
            let close_button = close.then(|| {
                let id = child(format!("close-{key}"));
                let visual = VisualState::of(&id, window, cx);
                let common = visual.read(cx).common(false);
                close_hovered = common != CommonState::Normal;
                let (style, background, foreground) = button_colors(styles::TAB_VIEW_CLOSE_BUTTON_STYLE, common, cx);
                let (background, foreground) = match common {
                    CommonState::Normal => (look.close_background, look.close_foreground),
                    _ => (background, foreground),
                };
                let on_close = self.on_close.clone();
                let button = glyph_box(&style, CLOSE_GLYPH, background, foreground, cx)
                    .id(id)
                    .ml(close_margin)
                    .tooltip(tool_tip(CLOSE_TOOLTIP))
                    .when(show_focus && target == Target::Close(index), |d| {
                        d.child(focus_rect([px(3.); 4], style.px(CONTROL, "CornerRadius"), cx))
                    })
                    // registered first so it runs after the button's own press tracking:
                    // the tab under the button is not pressed, clicked or dragged
                    .on_mouse_down(MouseButton::Left, |_, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                    });
                track_pointer(button, &visual).on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    if let Some(on_close) = on_close.as_ref() {
                        on_close(&index, window, cx);
                    }
                })
            });

            let [pl, pt, pr, pb] = look.padding;
            // the border and, on the selected tab, the -1,0,-1,1 margin around the padding
            let (pl, pt, pr, pb) = match is_selected {
                true => (pl, pt + px(1.), pr, pb + px(1.)),
                false => (pl + px(1.), pt + px(1.), pr + px(1.), pb + px(1.)),
            };

            let shift = {
                let s = state.read(cx);
                let target = match (dragging, over) {
                    (Some(from), Some(to)) if index > from && index <= to => -drag_width,
                    (Some(from), Some(to)) if index < from && index >= to => drag_width,
                    _ => 0.,
                };
                match s.shifts.get(&key) {
                    Some(track) if track.to == target => Some(*track),
                    Some(track) => Some(ScalarTrack {
                        from: track.value(now),
                        to: target,
                        start: now,
                        duration: Duration::from_millis(move_ms as u64),
                        ease: MOVE_EASE,
                    }),
                    None => (target != 0.).then(|| ScalarTrack {
                        from: 0.,
                        to: target,
                        start: now,
                        duration: Duration::from_millis(move_ms as u64),
                        ease: MOVE_EASE,
                    }),
                }
            };
            let dx = shift.map_or(0., |s| s.value(now));
            animating |= shift.is_some_and(|s| !s.done(now));
            state.update(cx, |s, _| match shift.filter(|t| !(t.done(now) && t.to == 0.)) {
                Some(track) => {
                    s.shifts.insert(key.clone(), track);
                }
                None => {
                    s.shifts.remove(&key);
                }
            });
            let appear = state.read(cx).appear.get(&key).map_or(1., |at| {
                let ms = now.saturating_duration_since(*at).as_secs_f32() * 1000. - ADD_DELAY_MS as f32;
                if animate { (ms / ADD_FADE_MS as f32).clamp(0., 1.) } else { 1. }
            });
            if appear < 1. {
                animating = true;
            } else {
                state.update(cx, |s, _| s.appear.remove(&key));
            }

            let hide_separator = [selected, hovered].iter().any(|i| i.is_some_and(|i| i == index || i == index + 1));
            let record = {
                let key = key.clone();
                let selected_bounds = is_selected.then(|| selected_bounds.clone());
                probe(&state, move |s, bounds| {
                    if let Some(slot) = selected_bounds {
                        slot.set(Some(bounds));
                    }
                    if s.dragging.is_some() || s.shifts.contains_key(&key) {
                        return false;
                    }
                    let seen = ((bounds.left() - s.row.left()).as_f32(), bounds.size.width.as_f32());
                    let changed = s.tabs.insert(key, seen) != Some(seen);
                    changed && s.overflow
                })
            };

            let body = is_selected.then(|| {
                selected_fill = parts.color("SelectedBackgroundPath", "Fill");
                let stroke = parts.color("TabContainer", "BorderBrush");
                [
                    div().absolute().inset_0().rounded_tl(look.radius).rounded_tr(look.radius).bg(selected_fill),
                    // the gradient border brush leaves the bottom 4px to the arcs
                    div()
                        .absolute()
                        .left(px(-1.))
                        .right(px(-1.))
                        .top_0()
                        .bottom(px(FLARE))
                        .rounded_tl(look.radius)
                        .rounded_tr(look.radius)
                        .border_l_1()
                        .border_t_1()
                        .border_r_1()
                        .border_color(stroke),
                ]
            });

            let click_state = state.clone();
            let click_focus = strip_focus.clone();
            let on_change = self.on_selection_change.clone();
            let middle_down = state.clone();
            let middle_up = state.clone();
            let middle_key = key.clone();
            let up_key = key.clone();
            let on_close = self.on_close.clone();
            let element = div()
                .id(id)
                .relative()
                .flex_none()
                .flex()
                .items_center()
                .h(px(item_height))
                .when_some(width, |d, w| d.w(px(w)))
                .left(px(dx))
                .pl(pl)
                .pt(pt)
                .pr(pr)
                .pb(pb)
                .opacity(if dragging == Some(index) { 0. } else { appear })
                .child(record)
                .when(!hide_separator, |d| {
                    d.child(div().absolute().right_0().top(separator_top).bottom(separator_bottom).w(px(1.)).bg(separator))
                })
                .children(body.into_iter().flatten())
                .when(!is_selected, |d| {
                    d.child(div().absolute().inset_0().rounded_tl(look.radius).rounded_tr(look.radius).bg(look.background))
                })
                .children(tab_content(icon.as_ref(), &header, &look, compact, 1., cx))
                .children(close_button)
                .when(show_focus && target == Target::Tab(index), |d| d.child(focus_rect([px(0.); 4], px(4.), cx)))
                // only the innermost tooltip shows
                .when(!close_hovered, |d| d.tooltip(tool_tip(header.clone())))
                .on_click(move |_, window, cx| {
                    click_focus.focus(window, cx);
                    click_state.update(cx, |s, cx| {
                        s.target = Target::Tab(index);
                        cx.notify();
                    });
                    if !is_selected && let Some(on_change) = on_change.as_ref() {
                        on_change(&index, window, cx);
                    }
                })
                .on_mouse_down(MouseButton::Middle, move |_, _, cx| middle_down.update(cx, |s, _| s.middle = Some(middle_key.clone())))
                .on_mouse_up(MouseButton::Middle, move |_, window, cx| {
                    let pressed = middle_up.update(cx, |s, _| s.middle.take());
                    if pressed.as_ref() == Some(&up_key)
                        && can_close
                        && let Some(on_close) = on_close.as_ref()
                    {
                        on_close(&index, window, cx);
                    }
                });
            let element = match self.can_reorder && self.on_reorder.is_some() {
                true => {
                    let drag_header = header.clone();
                    let drag_icon = icon.clone();
                    let drag_width = px(measured[index].1);
                    element.on_drag(TabViewDrag { state: state.clone(), index }, move |drag, _, _, cx| {
                        drag.state.update(cx, |s, _| {
                            s.dragging = Some(drag.index);
                            s.over = Some(drag.index);
                        });
                        let (icon, header) = (drag_icon.clone(), drag_header.clone());
                        cx.new(|_| TabDragPreview { icon, header, closable: close, selected: is_selected, compact, width: drag_width })
                    })
                }
                false => element,
            };
            let element = track_pointer(element, &visual);
            let element = match self.context_flyout.clone() {
                Some(menu) => {
                    let owner = child(format!("context-{key}"));
                    let flyout = crate::flyout::state(&owner, window, cx);
                    let opener = flyout.clone();
                    let can_open = menu.clone();
                    let element = element
                        .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                            if can_open(index).is_some() {
                                crate::flyout::open_at(&opener, event.position, window, cx)
                            }
                        })
                        .into_any_element();
                    match crate::flyout::is_visible(&flyout, cx).then(|| menu(index)).flatten() {
                        Some(menu) => crate::flyout::context_host(element, &owner, menu.into(), flyout, window, cx),
                        None => element,
                    }
                }
                None => element.into_any_element(),
            };
            // the line under a tab stays in its slot while the tab slides or fades
            let slot = div().relative().flex_none().when(!is_selected && dragging.is_none(), |d| {
                let left = if selected.is_some_and(|s| index == s + 1) { LINE_GAP } else { 0. };
                let right = if selected == Some(index + 1) { LINE_GAP } else { 0. };
                d.child(div().absolute().bottom_0().left(px(left)).right(px(right)).h(px(1.)).bg(line))
            });
            cells.push(slot.child(element));
        }
        let sliding = !state.read(cx).shifts.is_empty() || !ghosts.is_empty();
        let ghosts: Vec<AnyElement> = ghosts.iter().map(|g| ghost(g, now, item_height, cx)).collect();
        if animating {
            window.request_animation_frame();
        }

        // the row: the presenter's 4px ends around the tabs, and the selected tab's flares over them
        let end = |selected_here: bool, at_start: bool| {
            let short = if selected_here { END_SHORT } else { END_WIDTH };
            div().relative().flex_none().w(px(END_WIDTH)).h(px(item_height)).when(dragging.is_none(), |d| {
                let line = div().absolute().bottom_0().w(px(short)).h(px(1.)).bg(line);
                d.child(if at_start { line.left_0() } else { line.right_0() })
            })
        };
        let row_state = state.clone();
        let flares = selected.filter(|i| dragging != Some(*i)).map(|_| {
            let bounds = selected_bounds.clone();
            let stroke = line;
            canvas(
                |_, _, _| {},
                move |_, _, window, _| {
                    if let Some(tab) = bounds.get() {
                        paint_flares(tab, selected_fill, stroke, window);
                    }
                },
            )
            .absolute()
            .size_0()
        });
        let row = div()
            .relative()
            .flex_none()
            .flex()
            .left(px(-offset))
            // first, so the tabs measure against this frame's origin
            .child(probe(&row_state, move |s, bounds| {
                let resized = s.row.size.width != bounds.size.width;
                s.row = bounds;
                resized
            }))
            .child(end(selected == Some(0), true))
            .children(cells)
            .children(ghosts)
            .child(end(count > 0 && selected == Some(count - 1), false))
            .children(flares);

        let wheel = state.clone();
        let viewport = div()
            .relative()
            .flex()
            .pl(px(PRESENTER_PADDING))
            .when(overflow, |d| d.flex_1().min_w_0().overflow_hidden())
            // the ScrollViewer cuts sliding tabs off before the add button
            .when(!overflow, |d| d.flex_none().when(sliding && dragging.is_none(), |d| d.overflow_x_hidden()))
            .on_scroll(move |event: &ScrollEvent, window, cx| {
                let s = wheel.read(cx);
                let (view, max) = (s.viewport, s.max_offset());
                let delta = event.delta.pixel_delta(px(1.));
                let delta = if delta.y == px(0.) { delta.x.as_f32() } else { delta.y.as_f32() };
                let step = if event.delta.precise() { delta } else { delta * view * VIEWPORT_PER_LINE };
                let from = s.scroll_target();
                let to = (from - step).clamp(0., max);
                if to == from {
                    return;
                }
                let ms = if event.delta.precise() { 0 } else { motion_ms(MOVE_MS, cx) };
                wheel.update(cx, |s, cx| {
                    s.scroll_to(to, ms);
                    cx.notify();
                });
                window.refresh();
                cx.stop_propagation();
            })
            .child(row);

        let bottom_line = || div().absolute().left_0().right_0().bottom_0().h(px(1.)).bg(line);
        let still = dragging.is_none();
        let tabs_column = match overflow {
            true => {
                let back_disabled = at_target < 0.1 || max_offset < 0.1;
                let forward_disabled = at_target > max_offset - 0.1;
                div()
                    .flex_none()
                    .flex()
                    .items_end()
                    .w(px((strip_width - state.read(cx).header - state.read(cx).add - footer_width).max(0.)))
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .pl(back_l)
                            .pr(back_r)
                            .pb(back_b)
                            .when(still, |d| d.child(bottom_line()))
                            .child(scroll_button(child("scroll-back".into()), false, back_disabled, &state, window, cx)),
                    )
                    .child(viewport)
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .pl(forward_l)
                            .pr(forward_r)
                            .pb(forward_b)
                            .when(still, |d| d.child(bottom_line()))
                            .child(scroll_button(child("scroll-forward".into()), true, forward_disabled, &state, window, cx)),
                    )
            }
            false => div()
                .flex_none()
                .flex()
                .items_end()
                .child(div().relative().flex_none().w(px(LEFT_MIN)).h(px(item_height)).when(still, |d| d.child(bottom_line())))
                .child(viewport),
        };

        let header_column = div()
            .relative()
            .flex_none()
            .flex()
            .items_center()
            // the header and footer span the whole row, the 8px above the tabs too
            .self_stretch()
            .mt(-strip_pad)
            .min_w(px(LEFT_MIN))
            .child(probe(&state, |s, b| set(&mut s.header, b.size.width.as_f32())))
            .when(still, |d| d.child(bottom_line()))
            .children(self.header);

        let add_column = div()
            .relative()
            .flex_none()
            .child(probe(&state, |s, b| set(&mut s.add, b.size.width.as_f32())))
            .when(still, |d| d.child(bottom_line()))
            .when(self.add_button, |d| {
                let id = child("add".into());
                let visual = VisualState::of(&id, window, cx);
                let common = visual.read(cx).common(false);
                let (style, background, foreground) = button_colors(styles::TAB_VIEW_BUTTON_STYLE, common, cx);
                let on_add = self.on_add.clone();
                let button = glyph_box(&style, ADD_GLYPH, background, foreground, cx)
                    .id(id)
                    .tooltip(tool_tip(ADD_TOOLTIP))
                    .when(show_focus && target == Target::Add, |d| d.child(focus_rect([px(3.); 4], style.px(CONTROL, "CornerRadius"), cx)));
                let button = track_pointer(button, &visual).on_click(move |_, window, cx| {
                    if let Some(on_add) = on_add.as_ref() {
                        on_add(window, cx);
                    }
                });
                d.pl(add_l).pr(add_r).pb(add_b).child(button)
            });

        // RightContentColumn's MinWidth is its content's desired width
        let footer_column = div()
            .relative()
            .flex_grow(1.)
            .flex_shrink_0()
            .flex()
            .self_stretch()
            .mt(-strip_pad)
            .items_center()
            .when(self.footer_right, |d| d.justify_end())
            .when(still, |d| d.child(bottom_line()))
            .children(self.footer.map(|footer| {
                div().relative().flex_none().flex().child(probe(&state, |s, b| set(&mut s.footer, b.size.width.as_f32()))).child(footer)
            }));

        let keys_state = state.clone();
        let on_change = self.on_selection_change.clone();
        let on_add = self.on_add.clone();
        let on_close = self.on_close.clone();
        let has_add = self.add_button;
        let close_keys = (close_visible, closable.clone());
        let hover_state = state.clone();
        let drag_state = state.clone();
        let drop_state = state.clone();
        let on_reorder = self.on_reorder.clone();
        let strip = div()
            .id(child("strip".into()))
            .track_focus(&strip_focus.clone().tab_stop(true))
            .relative()
            .flex()
            .items_end()
            .w_full()
            .min_w_0()
            // the scrolling column keeps last frame's width while the window shrinks
            .overflow_hidden()
            .min_h(strip_pad + px(item_height))
            .pt(strip_pad)
            .bg(strip_background)
            // the first frame has no measurements to size the tabs from
            .when(strip_width == 0. && mode == TabViewWidthMode::Equal, |d| d.opacity(0.))
            .child(probe(&state, |s, b| set(&mut s.strip, b.size.width.as_f32())))
            .child(header_column)
            .child(tabs_column)
            .child(add_column)
            .child(footer_column)
            .when(!still, |d| d.child(bottom_line()))
            .on_hover(move |inside, window, cx| {
                let inside = *inside;
                hover_state.update(cx, |s, cx| {
                    s.pointer_in_strip = inside;
                    if !inside {
                        s.middle = None;
                        if s.pending {
                            s.pending = false;
                            s.brought = None;
                        }
                    }
                    cx.notify();
                });
                window.refresh();
            })
            .on_drag_move(move |event: &gpui_kit::DragMoveEvent<TabViewDrag>, window, cx| {
                let drag = event.drag(cx).clone();
                if drag.state != drag_state || !event.bounds.contains(&event.event.position) {
                    return;
                }
                let s = drag_state.read(cx);
                let x = (event.event.position.x - s.row.left()).as_f32();
                let centers: Vec<f32> = s.keys.iter().map(|k| s.tabs.get(k).map_or(0., |(x, w)| x + w / 2.)).collect();
                let to = drop_slot(&centers, drag.index, x);
                if s.over != Some(to) {
                    drag_state.update(cx, |s, _| s.over = Some(to));
                    window.refresh();
                }
            })
            .on_drop(move |drag: &TabViewDrag, window, cx| {
                if drag.state != drop_state {
                    return;
                }
                let to = drop_state.update(cx, |s, _| {
                    s.dragging = None;
                    s.shifts.clear();
                    s.tabs.clear();
                    s.over.take()
                });
                if let (Some(to), Some(handler)) = (to, on_reorder.as_ref())
                    && to != drag.index
                {
                    handler(drag.index, to, window, cx);
                }
                window.refresh();
            })
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let modifiers = event.keystroke.modifiers;
                if modifiers.control || modifiers.alt {
                    return;
                }
                let (close_visible, closable) = &close_keys;
                let target = keys_state.read(cx).target;
                let key = event.keystroke.key.as_str();
                match key {
                    "left" | "right" => {
                        // TabView::MoveFocus: each tab, its close button, then the add button
                        let mut order = Vec::new();
                        for (i, close) in close_visible.iter().enumerate() {
                            order.push(Target::Tab(i));
                            if *close {
                                order.push(Target::Close(i));
                            }
                        }
                        if has_add {
                            order.push(Target::Add);
                        }
                        let Some(at) = order.iter().position(|t| *t == target) else {
                            return;
                        };
                        let step = if key == "right" { 1 } else { order.len() - 1 };
                        let next = order[(at + step) % order.len()];
                        keys_state.update(cx, |s, cx| {
                            s.target = next;
                            if let Target::Tab(i) = next
                                && let Some(&(x, w)) = s.keys.get(i).and_then(|k| s.tabs.get(k))
                            {
                                let at = s.scroll_target();
                                let to = at.min(x).max(x + w - s.viewport).clamp(0., s.max_offset());
                                s.scroll_to(to, motion_ms(MOVE_MS, cx));
                            }
                            cx.notify();
                        });
                    }
                    // Up and Down would only move to the overlapping neighbour
                    "up" | "down" => {}
                    "enter" | "space" => match target {
                        Target::Tab(i) => {
                            if let Some(on_change) = on_change.as_ref() {
                                on_change(&i, window, cx);
                            }
                        }
                        Target::Close(i) if closable.get(i) == Some(&true) => {
                            if let Some(on_close) = on_close.as_ref() {
                                keys_state.update(cx, |s, _| s.target = Target::Tab(i));
                                on_close(&i, window, cx);
                            }
                        }
                        Target::Add => {
                            if let Some(on_add) = on_add.as_ref() {
                                on_add(window, cx);
                            }
                        }
                        _ => return,
                    },
                    _ => return,
                }
                window.refresh();
                cx.stop_propagation();
            });

        let accelerator_state = state.clone();
        let on_change = self.on_selection_change;
        let on_close = self.on_close;
        let mut root = div()
            .id(self.id.clone())
            .track_focus(&root_focus)
            .flex()
            .flex_col()
            // a TabView takes the width it is given, the tabs are sized from it
            .self_stretch()
            .min_w_0()
            .font_family(font_family)
            .child(strip)
            .children(content.map(|build| div().flex().flex_col().w_full().child(build(window, cx))))
            // the Ctrl+Tab, Ctrl+Shift+Tab and Ctrl+F4 accelerators
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let modifiers = event.keystroke.modifiers;
                let Some(current) = selected else { return };
                if !modifiers.control || modifiers.alt {
                    return;
                }
                match event.keystroke.key.as_str() {
                    "tab" => {
                        let step = if modifiers.shift { count - 1 } else { 1 };
                        if let Some(on_change) = on_change.as_ref() {
                            on_change(&((current + step) % count), window, cx);
                        }
                    }
                    "f4" if !modifiers.shift && closable.get(current) == Some(&true) => {
                        let Some(on_close) = on_close.as_ref() else {
                            return;
                        };
                        // closing from the keyboard resizes the tabs at once
                        accelerator_state.update(cx, |s, _| s.force = true);
                        on_close(&current, window, cx);
                    }
                    _ => return,
                }
                cx.stop_propagation();
            });
        root.style().refine(&self.style);
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_keeps_the_selection_or_takes_the_neighbour() {
        assert_eq!(tab_selection_after_close(2, 0, 2), Some(1));
        assert_eq!(tab_selection_after_close(1, 1, 2), Some(1));
        assert_eq!(tab_selection_after_close(2, 2, 2), Some(1));
        assert_eq!(tab_selection_after_close(0, 2, 2), Some(0));
        assert_eq!(tab_selection_after_close(0, 0, 0), None);
    }

    #[test]
    fn drop_slot_counts_the_tabs_left_of_the_pointer() {
        let centers = [50., 150., 250.];
        assert_eq!(drop_slot(&centers, 0, 40.), 0);
        assert_eq!(drop_slot(&centers, 0, 160.), 1);
        assert_eq!(drop_slot(&centers, 2, 10.), 0);
        assert_eq!(drop_slot(&centers, 0, 400.), 2);
    }
}
