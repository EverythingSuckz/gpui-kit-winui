use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;
use web_time::Instant;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Bounds, Context, DispatchPhase, ElementId, Entity, InteractiveElement as _, IntoElement, MouseMoveEvent,
    ParentElement as _, Pixels, Point, SharedString, StatefulInteractiveElement as _, Styled as _, Task, TextRun, Window, canvas, font, point, px,
};

use crate::ActiveWinUiTheme as _;
use crate::flyout::{FlyoutPlacement, FlyoutState, LINE, Surface, close, device_border};
use crate::templates::{CONTROL, Look, Template, styles};
use crate::tokens::keys;
use crate::visual::{VisualState, focus_rect, track_pointer};
use crate::zoom::{Div, div};

// CascadingMenuHelper: m_subMenuOverlapPixels and DefaultMenuShowDelay
const SUB_OVERLAP: f32 = 4.;
const SUB_DELAY: Duration = Duration::from_millis(400);
// KeyboardAcceleratorTextBlock: CaptionTextBlockStyle, Margin 24,0,0,0
const ACCELERATOR_SIZE: f32 = 12.;
const ACCELERATOR_LINE: f32 = 16.;
const ACCELERATOR_GAP: f32 = 24.;
// the templates' CheckGlyph and SubItemChevron: FontSize 12
const GLYPH: f32 = 12.;
const TOGGLE_GLYPH: &str = "\u{e73e}";
const TOGGLE_GAP: f32 = 16.;
const RADIO_GLYPH: &str = "\u{e915}";
const RADIO_GAP: f32 = 15.;
const CHEVRON: &str = "\u{e974}";
// the split item's inner Button style: FocusVisualMargin -3
const SPLIT_FOCUS_MARGIN: f32 = 3.;

type ItemHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// One command in a [`MenuFlyout`].
pub struct MenuFlyoutItem {
    text: SharedString,
    icon: Option<SharedString>,
    accelerator: Option<SharedString>,
    disabled: bool,
    on_click: Option<ItemHandler>,
}

impl MenuFlyoutItem {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            icon: None,
            accelerator: None,
            disabled: false,
            on_click: None,
        }
    }

    /// A 16px glyph from the symbol font, e.g. `"\u{E725}"`.
    pub fn icon(mut self, glyph: impl Into<SharedString>) -> Self {
        self.icon = Some(glyph.into());
        self
    }

    /// The shortcut shown at the end of the row, e.g. `"Ctrl+S"`. Bind the key itself with gpui's actions.
    pub fn accelerator_text(mut self, text: impl Into<SharedString>) -> Self {
        self.accelerator = Some(text.into());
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

/// A [`MenuFlyout`] command that switches on and off (`ToggleMenuFlyoutItem`).
pub struct ToggleMenuFlyoutItem {
    item: MenuFlyoutItem,
    checked: bool,
}

impl ToggleMenuFlyoutItem {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            item: MenuFlyoutItem::new(text),
            checked: false,
        }
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn icon(mut self, glyph: impl Into<SharedString>) -> Self {
        self.item = self.item.icon(glyph);
        self
    }

    pub fn accelerator_text(mut self, text: impl Into<SharedString>) -> Self {
        self.item = self.item.accelerator_text(text);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.item.disabled = disabled;
        self
    }

    /// Called with the new checked state. Set [`Self::checked`] first.
    pub fn on_click(mut self, handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        let checked = !self.checked;
        self.item = self.item.on_click(move |window, cx| handler(&checked, window, cx));
        self
    }
}

/// One choice of a group in a [`MenuFlyout`] (`RadioMenuFlyoutItem`); the app
/// keeps which one of the group is checked.
pub struct RadioMenuFlyoutItem {
    item: MenuFlyoutItem,
    checked: bool,
}

impl RadioMenuFlyoutItem {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            item: MenuFlyoutItem::new(text),
            checked: false,
        }
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn icon(mut self, glyph: impl Into<SharedString>) -> Self {
        self.item = self.item.icon(glyph);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.item.disabled = disabled;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.item = self.item.on_click(handler);
        self
    }
}

/// A [`MenuFlyout`] row that opens a menu of its own beside it (`MenuFlyoutSubItem`).
pub struct MenuFlyoutSubItem {
    item: MenuFlyoutItem,
    entries: Vec<MenuFlyoutEntry>,
}

impl MenuFlyoutSubItem {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            item: MenuFlyoutItem::new(text),
            entries: Vec::new(),
        }
    }

    pub fn icon(mut self, glyph: impl Into<SharedString>) -> Self {
        self.item = self.item.icon(glyph);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.item.disabled = disabled;
        self
    }

    pub fn item(mut self, item: impl Into<MenuFlyoutEntry>) -> Self {
        self.entries.push(item.into());
        self
    }

    pub fn items<T: Into<MenuFlyoutEntry>>(mut self, items: impl IntoIterator<Item = T>) -> Self {
        self.entries.extend(items.into_iter().map(Into::into));
        self
    }

    pub fn separator(mut self) -> Self {
        self.entries.push(MenuFlyoutEntry(Kind::Separator));
        self
    }
}

/// A [`MenuFlyout`] row in two halves: the command itself, and a chevron that
/// opens a submenu (`SplitMenuFlyoutItem`).
pub struct SplitMenuFlyoutItem {
    item: MenuFlyoutItem,
    entries: Vec<MenuFlyoutEntry>,
}

impl SplitMenuFlyoutItem {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            item: MenuFlyoutItem::new(text),
            entries: Vec::new(),
        }
    }

    pub fn icon(mut self, glyph: impl Into<SharedString>) -> Self {
        self.item = self.item.icon(glyph);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.item.disabled = disabled;
        self
    }

    /// Called when the main half is chosen.
    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.item = self.item.on_click(handler);
        self
    }

    pub fn item(mut self, item: impl Into<MenuFlyoutEntry>) -> Self {
        self.entries.push(item.into());
        self
    }

    pub fn items<T: Into<MenuFlyoutEntry>>(mut self, items: impl IntoIterator<Item = T>) -> Self {
        self.entries.extend(items.into_iter().map(Into::into));
        self
    }

    pub fn separator(mut self) -> Self {
        self.entries.push(MenuFlyoutEntry(Kind::Separator));
        self
    }
}

/// Any row of a [`MenuFlyout`].
pub struct MenuFlyoutEntry(Kind);

enum Kind {
    Item(MenuFlyoutItem),
    Toggle(ToggleMenuFlyoutItem),
    Radio(RadioMenuFlyoutItem),
    Sub(MenuFlyoutSubItem),
    Split(SplitMenuFlyoutItem),
    Separator,
}

impl MenuFlyoutEntry {
    fn item(&self) -> Option<&MenuFlyoutItem> {
        match &self.0 {
            Kind::Item(item) => Some(item),
            Kind::Toggle(toggle) => Some(&toggle.item),
            Kind::Radio(radio) => Some(&radio.item),
            Kind::Sub(sub) => Some(&sub.item),
            Kind::Split(split) => Some(&split.item),
            Kind::Separator => None,
        }
    }

    fn act(&self) -> Act {
        match (&self.0, self.item()) {
            (Kind::Sub(sub), Some(item)) if !item.disabled => Act::Open(first_usable(&sub.entries)),
            (Kind::Split(split), Some(item)) if !item.disabled => Act::Split(item.on_click.clone(), first_usable(&split.entries)),
            (_, Some(item)) if !item.disabled => Act::Invoke(item.on_click.clone()),
            _ => Act::Skip,
        }
    }
}

fn first_usable(entries: &[MenuFlyoutEntry]) -> Option<usize> {
    entries.iter().position(|e| !matches!(e.act(), Act::Skip))
}

impl From<MenuFlyoutItem> for MenuFlyoutEntry {
    fn from(item: MenuFlyoutItem) -> Self {
        Self(Kind::Item(item))
    }
}

impl From<ToggleMenuFlyoutItem> for MenuFlyoutEntry {
    fn from(item: ToggleMenuFlyoutItem) -> Self {
        Self(Kind::Toggle(item))
    }
}

impl From<RadioMenuFlyoutItem> for MenuFlyoutEntry {
    fn from(item: RadioMenuFlyoutItem) -> Self {
        Self(Kind::Radio(item))
    }
}

impl From<MenuFlyoutSubItem> for MenuFlyoutEntry {
    fn from(item: MenuFlyoutSubItem) -> Self {
        Self(Kind::Sub(item))
    }
}

impl From<SplitMenuFlyoutItem> for MenuFlyoutEntry {
    fn from(item: SplitMenuFlyoutItem) -> Self {
        Self(Kind::Split(item))
    }
}

/// A WinUI 3 menu flyout, opened by the [`crate::Button`] it is given to with
/// [`crate::Button::flyout`]. Above the button and centred unless
/// [`MenuFlyout::placement`] says otherwise.
#[derive(Default)]
pub struct MenuFlyout {
    entries: Vec<MenuFlyoutEntry>,
    pub(crate) placement: Option<FlyoutPlacement>,
}

impl MenuFlyout {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn placement(mut self, placement: FlyoutPlacement) -> Self {
        self.placement = Some(placement);
        self
    }

    pub fn item(mut self, item: impl Into<MenuFlyoutEntry>) -> Self {
        self.entries.push(item.into());
        self
    }

    pub fn items<T: Into<MenuFlyoutEntry>>(mut self, items: impl IntoIterator<Item = T>) -> Self {
        self.entries.extend(items.into_iter().map(Into::into));
        self
    }

    pub fn separator(mut self) -> Self {
        self.entries.push(MenuFlyoutEntry(Kind::Separator));
        self
    }
}

/// The open submenus, and where the pointer and keyboard are.
#[derive(Default)]
pub(crate) struct MenuState {
    /// The menu's own bounds.
    pub(crate) panel: Bounds<Pixels>,
    /// Outermost first.
    subs: Vec<OpenSub>,
    /// The row keyboard focus is on, in the innermost open menu.
    cursor: Option<usize>,
    /// The focus is on a split row's chevron half.
    secondary: bool,
    /// Depth and row under the pointer, and whether that part opens a submenu.
    hovered: Option<(usize, usize, bool)>,
    /// Opened by touch, which gets the roomier padding.
    touch: bool,
    pending: Option<Task<()>>,
}

struct OpenSub {
    index: usize,
    opened_at: Instant,
    owner: Bounds<Pixels>,
    panel: Bounds<Pixels>,
}

impl MenuState {
    pub(crate) fn new(touch: bool) -> Self {
        Self { touch, ..Self::default() }
    }

    /// Whether `position` is over one of the open submenus.
    pub(crate) fn contains(&self, position: &Point<Pixels>) -> bool {
        self.subs.iter().any(|s| s.panel.contains(position))
    }

    fn open(&mut self, depth: usize, index: usize, cursor: Option<usize>) {
        self.pending = None;
        self.cursor = cursor;
        self.secondary = false;
        if self.subs.get(depth).is_some_and(|s| s.index == index) {
            return;
        }
        self.subs.truncate(depth);
        self.subs.push(OpenSub {
            index,
            opened_at: Instant::now(),
            owner: Bounds::default(),
            panel: Bounds::default(),
        });
    }

    fn after_delay(&mut self, cx: &mut Context<FlyoutState>, act: impl FnOnce(&mut MenuState) + 'static) {
        self.pending = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SUB_DELAY).await;
            this.update(cx, |s, cx| {
                act(&mut s.menu);
                cx.notify();
            })
            .ok();
        }));
    }

    fn hover(&mut self, depth: usize, index: usize, opens: bool, cx: &mut Context<FlyoutState>) {
        if self.hovered == Some((depth, index, opens)) {
            return;
        }
        self.hovered = Some((depth, index, opens));
        self.cursor = None;
        self.pending = None;
        match self.subs.get(depth) {
            Some(open) if opens && open.index == index => {}
            _ if opens => self.after_delay(cx, move |m| m.open(depth, index, None)),
            Some(_) => self.after_delay(cx, move |m| m.subs.truncate(depth)),
            None => {}
        }
        cx.notify();
    }
}

/// What the keyboard does on a row.
enum Act {
    Skip,
    Invoke(Option<ItemHandler>),
    /// Opens a submenu, moving to this row in it.
    Open(Option<usize>),
    /// A split row: invoke on one half, open on the other.
    Split(Option<ItemHandler>, Option<usize>),
}

/// An open submenu, ready to be placed.
pub(crate) struct SubMenu {
    /// Records the panel's bounds, border included.
    pub(crate) measure: AnyElement,
    pub(crate) surface: Surface,
    pub(crate) opened_at: Instant,
    pub(crate) position: Point<Pixels>,
    pub(crate) height: f32,
    /// It opens upwards, so it slides in from below.
    pub(crate) up: bool,
}

pub(crate) struct Menu {
    pub(crate) surface: Surface,
    pub(crate) subs: Vec<SubMenu>,
    pub(crate) keys: MenuKeys,
}

/// Handles the menu's keys for every open level.
pub(crate) struct MenuKeys(Vec<Vec<Act>>);

impl MenuKeys {
    /// Returns whether the key was the menu's.
    pub(crate) fn press(&self, key: &str, state: &Entity<FlyoutState>, window: &mut Window, cx: &mut App) -> bool {
        let depth = state.read(cx).menu.subs.len().min(self.0.len() - 1);
        let acts = &self.0[depth];
        let cursor = state.read(cx).menu.cursor.filter(|i| *i < acts.len());
        let split = |i: usize| matches!(acts[i], Act::Split(..));
        let secondary = state.read(cx).menu.secondary && cursor.is_some_and(split);
        let focus = |i: Option<usize>, secondary: bool, cx: &mut App| {
            state.update(cx, |s, cx| {
                s.menu.cursor = i;
                s.menu.secondary = secondary;
                s.menu.hovered = None;
                cx.notify();
            });
            true
        };
        let usable = |i: &usize| !matches!(acts[*i], Act::Skip);
        let n = acts.len();
        // a split row's halves take Right/Down and Left/Up before the menu does
        if let Some(i) = cursor.filter(|i| split(*i)) {
            match key {
                "right" | "down" if !secondary => return focus(Some(i), true, cx),
                "left" | "up" if secondary => return focus(Some(i), false, cx),
                _ => {}
            }
        }
        let open = |index: usize, first: Option<usize>, cx: &mut App| {
            state.update(cx, |s, cx| {
                s.menu.open(depth, index, first);
                cx.notify();
            });
            true
        };
        let invoke = |on_click: &Option<ItemHandler>, window: &mut Window, cx: &mut App| {
            close(state, cx);
            if let Some(on_click) = on_click {
                on_click(window, cx);
            }
            true
        };
        match key {
            // CycleFocus wraps around at the ends
            "down" => focus((0..n).map(|i| (cursor.map_or(0, |c| c + 1) + i) % n).find(usable), false, cx),
            "up" => {
                // coming from below lands on the chevron half
                let to = (0..n).map(|i| (cursor.unwrap_or(0) + 2 * n - 1 - i) % n).find(usable);
                focus(to, to.is_some_and(split), cx)
            }
            "home" => focus((0..n).find(usable), false, cx),
            "end" => focus((0..n).rev().find(usable), false, cx),
            "left" | "escape" if depth > 0 => {
                let parent = &self.0[depth - 1];
                state.update(cx, |s, cx| {
                    s.menu.pending = None;
                    s.menu.cursor = s.menu.subs.pop().map(|sub| sub.index);
                    s.menu.secondary = s.menu.cursor.is_some_and(|i| matches!(parent.get(i), Some(Act::Split(..))));
                    cx.notify();
                });
                true
            }
            "escape" => {
                close(state, cx);
                true
            }
            "right" | "enter" | "space" => match cursor.map(|i| (i, &acts[i])) {
                Some((i, Act::Open(first))) => open(i, *first, cx),
                Some((i, Act::Split(_, first))) if secondary => open(i, *first, cx),
                Some((_, Act::Split(on_click, _) | Act::Invoke(on_click))) if key != "right" => invoke(on_click, window, cx),
                _ => false,
            },
            _ => false,
        }
    }
}

/// The menu and its open submenus.
pub(crate) fn build(owner: &ElementId, menu: MenuFlyout, state: &Entity<FlyoutState>, window: &mut Window, cx: &mut App) -> Menu {
    let mut keys = Vec::new();
    let mut subs = Vec::new();
    let mut path = String::new();
    let (surface, mut next) = level(owner, &path, 0, menu.entries, state, &mut keys, window, cx);
    while let Some(entries) = next.take() {
        let depth = subs.len();
        let open = &state.read(cx).menu.subs[depth];
        let (index, opened_at, item, panel) = (open.index, open.opened_at, open.owner, open.panel.size);
        path = format!("{path}{index}-");
        let (surface, deeper) = level(owner, &path, depth + 1, entries, state, &mut keys, window, cx);
        let (position, up) = place(item, panel, window.viewport_size());
        let height = if item.size.width > px(0.) { panel.height.as_f32() } else { 0. };
        let measure = {
            let state = state.clone();
            canvas(
                move |bounds, _, cx| {
                    state.update(cx, |s, _| {
                        if let Some(open) = s.menu.subs.get_mut(depth) {
                            // it slides in once its size is known
                            if open.panel.size.height == px(0.) || open.owner.size.width == px(0.) {
                                open.opened_at = Instant::now();
                            }
                            open.panel = bounds;
                        }
                    })
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
        };
        subs.push(SubMenu {
            surface,
            measure: measure.into_any_element(),
            opened_at,
            position,
            height,
            up,
        });
        next = deeper;
    }
    Menu {
        surface,
        subs,
        keys: MenuKeys(keys),
    }
}

/// `CascadingMenuHelper::GetPositionAndDirection`, with the window as the available bounds.
fn place(item: Bounds<Pixels>, panel: gpui_kit::Size<Pixels>, room: gpui_kit::Size<Pixels>) -> (Point<Pixels>, bool) {
    let overlap = px(SUB_OVERLAP);
    let right_space = room.width - item.right();
    let x = if panel.width <= right_space {
        item.right() - overlap
    } else if panel.width < item.left() {
        item.left() - panel.width + overlap
    } else {
        room.width - panel.width
    };
    if panel.height <= room.height - item.top() {
        (point(x, item.top()), false)
    } else if item.bottom() >= panel.height {
        (point(x, item.bottom() - panel.height), true)
    } else {
        (point(x, px(0.)), true)
    }
}

/// One menu's surface, and the entries of the submenu open from it.
#[allow(clippy::too_many_arguments)]
fn level(
    owner: &ElementId,
    path: &str,
    depth: usize,
    entries: Vec<MenuFlyoutEntry>,
    state: &Entity<FlyoutState>,
    keys: &mut Vec<Vec<Act>>,
    window: &mut Window,
    cx: &mut App,
) -> (Surface, Option<Vec<MenuFlyoutEntry>>) {
    keys.push(entries.iter().map(MenuFlyoutEntry::act).collect());
    let theme = cx.winui();
    let presenter = Template::get(styles::DEFAULT_MENU_FLYOUT_PRESENTER_STYLE).expect("menu flyout presenter template");
    let separator = Template::get(styles::DEFAULT_MENU_FLYOUT_SEPARATOR_STYLE).expect("menu flyout separator template");
    let frame = Look::new(presenter, &[], None, cx);
    let [bl, bt, br, bb] = device_border(frame.edges(CONTROL, "BorderThickness"), window);
    let [pl, pt, pr, pb] = frame.edges(CONTROL, "Padding");
    let radius = frame.px(CONTROL, "CornerRadius");
    let border = frame.color(CONTROL, "BorderBrush");
    let min_width = frame.px(CONTROL, "MinWidth");
    // the presenter's own background is transparent over a system acrylic
    // backdrop; in-app acrylic's colour stands in for it
    let bg = theme.color(keys::ACRYLIC_BACKGROUND_FILL_COLOR_DEFAULT_BRUSH);
    let sep_look = Look::new(separator, &[], None, cx);
    let sep_color = sep_look.color(CONTROL, "Background");
    let [_, sep_t, _, sep_b] = sep_look.edges(CONTROL, "Padding");
    let sep_h = theme.number(keys::MENU_FLYOUT_SEPARATOR_HEIGHT);
    let text = theme.color(keys::TEXT_FILL_COLOR_PRIMARY);
    let family = theme.font_family.clone();

    // KeyboardAcceleratorTextMinWidth: the shortcuts line up in a column
    let accelerator_width = entries
        .iter()
        .filter_map(|e| e.item()?.accelerator.clone())
        .map(|accelerator| {
            let run = TextRun {
                len: accelerator.len(),
                font: font(family.clone()),
                color: text,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            window
                .text_system()
                .shape_line(accelerator, px(ACCELERATOR_SIZE), &[run], None)
                .width
                .ceil()
        })
        .reduce(Pixels::max);
    let any_icon = entries.iter().any(|e| e.item().is_some_and(|i| i.icon.is_some()));
    let any_check = entries.iter().any(|e| matches!(e.0, Kind::Toggle(_) | Kind::Radio(_)));
    // MenuFlyoutPresenter narrows the padding unless touch opened the menu
    let padding = if state.read(cx).menu.touch {
        "DefaultPadding"
    } else {
        "NarrowPadding"
    };
    let shared = Shared {
        any_icon,
        any_check,
        accelerator_width,
        depth,
        padding,
    };

    let open = state.read(cx).menu.subs.get(depth).map(|s| s.index);
    let mut open_entries = None;
    let mut rows = Vec::with_capacity(entries.len());
    for (index, entry) in entries.into_iter().enumerate() {
        if let Kind::Separator = entry.0 {
            let line = div().w_full().h(px(sep_h)).bg(sep_color);
            rows.push(
                div()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .h(sep_t + px(sep_h) + sep_b)
                    .child(line)
                    .into_any_element(),
            );
            continue;
        }
        let id = ElementId::NamedChild(Arc::new(owner.clone()), format!("winui-flyout-item-{path}{index}").into());
        let (row, sub) = row(id, index, entry, open == Some(index), &shared, state, window, cx);
        rows.push(row);
        open_entries = open_entries.or(sub);
    }

    let element = div()
        .relative()
        .flex()
        .flex_col()
        .min_w(min_width)
        .pl(pl)
        .pt(pt)
        .pr(pr)
        .pb(pb)
        .rounded(radius)
        .bg(bg)
        .border_color(border)
        .border_l(bl)
        .border_t(bt)
        .border_r(br)
        .border_b(bb)
        .text_color(text)
        .children(rows);
    (Surface { element, radius }, open_entries)
}

/// What a menu's rows have in common.
struct Shared {
    any_icon: bool,
    any_check: bool,
    accelerator_width: Option<Pixels>,
    depth: usize,
    padding: &'static str,
}

impl Shared {
    /// The templates' `CheckPlaceholderStates` state.
    fn placeholder(&self) -> &'static str {
        match (self.any_check, self.any_icon) {
            (true, true) => "CheckAndIconPlaceholder",
            (true, false) => "CheckPlaceholder",
            (false, true) => "IconPlaceholder",
            (false, false) => "NoPlaceholder",
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn row(
    id: ElementId,
    index: usize,
    entry: MenuFlyoutEntry,
    open: bool,
    shared: &Shared,
    state: &Entity<FlyoutState>,
    window: &mut Window,
    cx: &mut App,
) -> (AnyElement, Option<Vec<MenuFlyoutEntry>>) {
    let depth = shared.depth;
    // (glyph, gap after it, checked)
    let (item, check, sub, style) = match entry.0 {
        Kind::Item(item) => (item, None, None, styles::DEFAULT_MENU_FLYOUT_ITEM_STYLE),
        Kind::Toggle(t) => (
            t.item,
            Some((TOGGLE_GLYPH, TOGGLE_GAP, t.checked)),
            None,
            styles::DEFAULT_TOGGLE_MENU_FLYOUT_ITEM_STYLE,
        ),
        Kind::Radio(r) => (
            r.item,
            Some((RADIO_GLYPH, RADIO_GAP, r.checked)),
            None,
            styles::DEFAULT_RADIO_MENU_FLYOUT_ITEM_STYLE,
        ),
        Kind::Sub(s) => (s.item, None, Some(s.entries), styles::DEFAULT_MENU_FLYOUT_SUB_ITEM_STYLE),
        Kind::Split(s) => return split_row(id, index, s, open, shared, state, window, cx),
        Kind::Separator => return (gpui_kit::Empty.into_any_element(), None),
    };
    let template = Template::get(style).expect("menu flyout item template");
    let is_sub = sub.is_some();
    let visual = VisualState::of(&id, window, cx);
    let common = if open {
        "SubMenuOpened"
    } else {
        visual.read(cx).common(item.disabled).name()
    };
    let checked = match (check, shared.any_icon) {
        (Some((_, _, true)), true) => "CheckedWithIcon",
        (Some((_, _, false)), true) => "UncheckedWithIcon",
        (Some((_, _, true)), false) => "Checked",
        _ => "Unchecked",
    };
    let look = Look::new(template, &[common, shared.placeholder(), checked, shared.padding], None, cx);
    let [ml, mt, mr, mb] = look.edges("LayoutRoot", "Margin");
    let [pad_l, pad_t, pad_r, pad_b] = look.edges("LayoutRoot", "Padding");
    // a check takes its own column, so only the icon moves the text
    let text_l = match check {
        Some(_) if shared.any_icon => cx.winui().edges(keys::MENU_FLYOUT_ITEM_PLACEHOLDER_THEME_THICKNESS)[0],
        Some(_) => px(0.),
        None => look.edges("TextBlock", "Margin")[0],
    };
    let icon_l = if check.is_none() && shared.any_check {
        look.edges("IconRoot", "Margin")[0]
    } else {
        px(0.)
    };
    let fg = look.color("TextBlock", "Foreground");
    let icon_fg = look.color("IconContent", "Foreground");
    let theme = cx.winui();
    let symbol = theme.symbol_font();
    let accelerator_fg = theme.color(match common {
        "PointerOver" => keys::MENU_FLYOUT_ITEM_KEYBOARD_ACCELERATOR_TEXT_FOREGROUND_POINTER_OVER,
        "Pressed" => keys::MENU_FLYOUT_ITEM_KEYBOARD_ACCELERATOR_TEXT_FOREGROUND_PRESSED,
        "Disabled" => keys::MENU_FLYOUT_ITEM_KEYBOARD_ACCELERATOR_TEXT_FOREGROUND_DISABLED,
        _ => keys::MENU_FLYOUT_ITEM_KEYBOARD_ACCELERATOR_TEXT_FOREGROUND,
    });
    let [chevron_l, _, chevron_r, chevron_b] = theme.edges(keys::MENU_FLYOUT_ITEM_CHEVRON_MARGIN);
    let menu = &state.read(cx).menu;
    let focused = menu.subs.len() == depth && menu.cursor == Some(index);
    let glyph = |content: SharedString, size: f32| glyph(content, size, symbol.clone());

    let hover = state.clone();
    let mut row = div()
        .id(id)
        .relative()
        .flex()
        .items_center()
        .pl(pad_l)
        .pt(pad_t)
        .pr(pad_r)
        .pb(pad_b)
        .rounded(look.px(CONTROL, "CornerRadius"))
        .bg(look.color("LayoutRoot", "Background"))
        .whitespace_nowrap()
        .text_size(look.px(CONTROL, "FontSize"))
        .line_height(px(LINE))
        .on_mouse_move(move |_, _, cx| hover.update(cx, |s, cx| s.menu.hover(depth, index, is_sub && !item.disabled, cx)))
        .when_some(check, |d, (check, gap, checked)| {
            d.child(
                glyph(check.into(), GLYPH)
                    .mr(px(gap))
                    .text_color(look.color("CheckGlyph", "Foreground"))
                    .opacity(if checked { 1. } else { 0. }),
            )
        })
        .child(
            div()
                .relative()
                .flex_1()
                .when_some(item.icon, |d, icon| {
                    d.child(
                        glyph(icon, 16.)
                            .absolute()
                            .left(icon_l)
                            .top(px((LINE - 16.) / 2.))
                            .text_color(icon_fg),
                    )
                })
                .child(div().ml(text_l).text_color(fg).child(item.text)),
        );
    if focused {
        // the item's focus rect goes around its LayoutRoot margin
        row = row.child(focus_rect([ml, mt, mr, mb], look.px(CONTROL, "CornerRadius"), cx));
    }
    if is_sub {
        row = row.child(
            glyph(CHEVRON.into(), GLYPH)
                .ml(chevron_l)
                .mr(chevron_r)
                .mb(chevron_b)
                .text_color(look.color("SubItemChevron", "Foreground")),
        );
    } else if let Some(width) = shared.accelerator_width {
        row = row.child(
            div()
                .flex_none()
                .ml(px(ACCELERATOR_GAP))
                .min_w(width)
                .text_size(px(ACCELERATOR_SIZE))
                .line_height(px(ACCELERATOR_LINE))
                .text_color(accelerator_fg)
                .children(item.accelerator),
        );
    }
    if !item.disabled {
        let state = state.clone();
        let on_click = item.on_click;
        row = row.on_click(move |_, window, cx| {
            if is_sub {
                state.update(cx, |s, cx| {
                    s.menu.open(depth, index, None);
                    cx.notify();
                });
                return;
            }
            close(&state, cx);
            if let Some(on_click) = on_click.as_ref() {
                on_click(window, cx);
            }
        });
    }
    let slot = slot([ml, mt, mr, mb], [pad_t, pad_b], track_pointer(row, &visual)).when(open, |d| d.child(measure_owner(state, depth)));
    (slot.into_any_element(), sub.filter(|_| open))
}

/// The row's margins are inside a slot of a whole height: gpui rounds a margin
/// of its own to whole pixels, which drifts the rows apart from WinUI's at 125%.
fn slot([ml, mt, mr, mb]: [Pixels; 4], [pad_t, pad_b]: [Pixels; 2], row: impl IntoElement) -> Div {
    div()
        .relative()
        .flex()
        .flex_col()
        .justify_center()
        .h(mt + pad_t + px(LINE) + pad_b + mb)
        .pl(ml)
        .pr(mr)
        .child(row)
}

fn glyph(content: SharedString, size: f32, symbol: SharedString) -> Div {
    div()
        .flex_none()
        .size(px(size))
        .flex()
        .items_center()
        .justify_center()
        .font_family(symbol)
        .text_size(px(size))
        .line_height(px(size))
        .child(content)
}

/// Records where the row whose submenu is open sits.
fn measure_owner(state: &Entity<FlyoutState>, depth: usize) -> impl IntoElement + use<> {
    let state = state.clone();
    let measure = move |bounds: Bounds<Pixels>, _: &mut Window, cx: &mut App| {
        state.update(cx, |s, _| {
            if let Some(open) = s.menu.subs.get_mut(depth) {
                open.owner = bounds;
            }
        })
    };
    canvas(measure, |_, _, _, _| {}).absolute().inset_0()
}

/// `SplitMenuFlyoutItem`: two buttons behind one line of content.
#[allow(clippy::too_many_arguments)]
fn split_row(
    id: ElementId,
    index: usize,
    split: SplitMenuFlyoutItem,
    open: bool,
    shared: &Shared,
    state: &Entity<FlyoutState>,
    window: &mut Window,
    cx: &mut App,
) -> (AnyElement, Option<Vec<MenuFlyoutEntry>>) {
    let depth = shared.depth;
    let SplitMenuFlyoutItem { item, entries } = split;
    let disabled = item.disabled;
    let template = Template::get(styles::DEFAULT_SPLIT_MENU_FLYOUT_ITEM_STYLE).expect("split menu flyout item template");
    let ids = ["primary", "secondary"].map(|part| ElementId::NamedChild(Arc::new(id.clone()), part.into()));
    let visuals = ids.clone().map(|part| VisualState::of(&part, window, cx));
    let [primary, secondary] = [visuals[0].read(cx), visuals[1].read(cx)];
    let menu = &state.read(cx).menu;
    let focused = (menu.subs.len() == depth && menu.cursor == Some(index)).then_some(menu.secondary);
    // over the main half the close timer is running, which drops SubMenuOpened
    let opened = open && menu.hovered != Some((depth, index, false));
    // ChangeVisualState's order
    let common = if disabled {
        "Disabled"
    } else if opened {
        "SubMenuOpened"
    } else if primary.is_pressed() {
        "PrimaryPressed"
    } else if secondary.is_pressed() {
        "SecondaryPressed"
    } else if primary.is_hovered() {
        "PrimaryPointerOver"
    } else if secondary.is_hovered() {
        "SecondaryPointerOver"
    } else {
        "Normal"
    };
    let look = Look::new(template, &[common, shared.placeholder(), shared.padding], None, cx);
    let margin = look.edges("RootGrid", "Margin");
    let [pad_l, pad_t, pad_r, pad_b] = look.edges("LayoutGrid", "Padding");
    let text_l = look.edges("TextBlock", "Margin")[0];
    let icon_l = if shared.any_check {
        look.edges("IconRoot", "Margin")[0]
    } else {
        px(0.)
    };
    let radius = look.px(CONTROL, "CornerRadius");
    let fg = look.color("TextBlock", "Foreground");
    let icon_fg = look.color("IconContent", "Foreground");
    let chevron_fg = look.color("FlyoutButtonChevron", "Foreground");
    let symbol = cx.winui().symbol_font();
    let [chevron_l, _, chevron_r, chevron_b] = cx.winui().edges(keys::MENU_FLYOUT_ITEM_CHEVRON_MARGIN);
    let chevron_w = look.px("SecondaryButton", "Width");

    let [primary_id, secondary_id] = ids;
    let half = |part: ElementId, name: &'static str, opens: bool| {
        let hover = state.clone();
        div()
            .id(part)
            .absolute()
            .top_0()
            .bottom_0()
            .bg(look.color(name, "Background"))
            .on_mouse_move(move |_, _, cx| hover.update(cx, |s, cx| s.menu.hover(depth, index, opens && !disabled, cx)))
            .when(focused == Some(opens), |d| {
                d.child(focus_rect([px(SPLIT_FOCUS_MARGIN); 4], radius, cx))
            })
    };
    // the row's rounded corners clip both halves
    let mut primary = half(primary_id, "PrimaryButton", false)
        .left_0()
        .right(chevron_w)
        .rounded_tl(radius)
        .rounded_bl(radius);
    let mut secondary = half(secondary_id, "SecondaryButton", true)
        .right_0()
        .w(chevron_w)
        .rounded_tr(radius)
        .rounded_br(radius);
    if !disabled {
        let closing = state.clone();
        let on_click = item.on_click;
        primary = primary.on_click(move |_, window, cx| {
            close(&closing, cx);
            if let Some(on_click) = on_click.as_ref() {
                on_click(window, cx);
            }
        });
        let toggling = state.clone();
        secondary = secondary.on_click(move |_, _, cx| {
            toggling.update(cx, |s, cx| {
                if s.menu.subs.get(depth).is_some_and(|o| o.index == index) {
                    s.menu.pending = None;
                    s.menu.subs.truncate(depth);
                } else {
                    s.menu.open(depth, index, None);
                }
                cx.notify();
            })
        });
    }
    let line = div()
        .w(look.px("SeparatorGrid", "Width"))
        .h(look.px("SeparatorGrid", "Height"))
        .bg(look.color("SeparatorGrid", "Background"));
    let divider = div()
        .absolute()
        .top_0()
        .bottom_0()
        .right(chevron_w)
        .flex()
        .items_center()
        .child(line);
    let content = div()
        .relative()
        .flex()
        .items_center()
        .pl(pad_l)
        .pt(pad_t)
        .pr(pad_r)
        .pb(pad_b)
        .child(
            div()
                .relative()
                .flex_1()
                .when_some(item.icon, |d, icon| {
                    d.child(
                        glyph(icon, 16., symbol.clone())
                            .absolute()
                            .left(icon_l)
                            .top(px((LINE - 16.) / 2.))
                            .text_color(icon_fg),
                    )
                })
                .child(div().ml(text_l).text_color(fg).child(item.text)),
        )
        .child(
            glyph(CHEVRON.into(), GLYPH, symbol.clone())
                .ml(chevron_l)
                .mr(chevron_r)
                .mb(chevron_b)
                .text_color(chevron_fg),
        );
    let row = div()
        .relative()
        .h(pad_t + px(LINE) + pad_b)
        .whitespace_nowrap()
        .text_size(look.px(CONTROL, "FontSize"))
        .line_height(px(LINE))
        .child(track_pointer(primary, &visuals[0]))
        .child(track_pointer(secondary, &visuals[1]))
        .child(divider)
        .child(content);
    let slot = slot(margin, [pad_t, pad_b], row).when(open, |d| d.child(measure_owner(state, depth)));
    (slot.into_any_element(), open.then_some(entries))
}

/// Closes the submenus once the pointer has left them and the row they opened from.
pub(crate) fn watch_pointer(state: &Entity<FlyoutState>) -> impl IntoElement + use<> {
    let state = state.clone();
    canvas(
        |_, _, _| {},
        move |_, _, window, _| {
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                let menu = &state.read(cx).menu;
                if phase != DispatchPhase::Capture
                    || menu.subs.is_empty()
                    || menu.hovered.is_none()
                    || menu.panel.contains(&e.position)
                    || menu.contains(&e.position)
                {
                    return;
                }
                state.update(cx, |s, cx| {
                    s.menu.hovered = None;
                    s.menu.after_delay(cx, |m| m.subs.clear());
                });
            });
        },
    )
    .absolute()
    .size_0()
}
