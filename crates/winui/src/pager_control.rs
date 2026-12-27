//! WinUI's PagerControl.
use std::rc::Rc;
use std::sync::Arc;

use web_time::Instant;

use gpui_kit::base;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, ElementId, Entity, InteractiveElement as _, IntoElement, ParentElement, Refineable as _,
    RenderOnce, SharedString, StatefulInteractiveElement as _, StyleRefinement, Styled, Subscription, Window, px,
};

use crate::ActiveWinUiTheme as _;
use crate::templates::{CONTROL, Look, Override, Template, styles};
use crate::tokens::keys;
use crate::visual::{Spring, VisualState, track_pointer};
use crate::{Button, ComboBox, NumberBox, NumberBoxChanged, NumberBoxState};
use crate::zoom::div;

type ChangeHandler = Rc<dyn Fn(&usize, &mut Window, &mut App)>;

// c_AutoDisplayModeNumberOfPagesThreshold, c_infiniteModeComboBoxItemsIncrement (PagerControl.cpp)
const AUTO_COMBO_BOX_BELOW: i32 = 10;
const INFINITE_COMBO_ITEMS: i32 = 100;
// the number panel's StackLayout Spacing
const SPACING: f32 = 5.;
// SymbolIcon Symbol="More" at SymbolIcon's 20px
const ELLIPSIS: &str = "\u{e10c}";
const ELLIPSIS_SIZE: f32 = 20.;
// `Row::shown` of an item that is fully in
const SHOWN: f32 = 100.;

/// How the pager lets the user pick a page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PagerControlDisplayMode {
    /// A combo box below 10 pages, otherwise a number box.
    #[default]
    Auto,
    ComboBox,
    NumberBox,
    /// A row of page number buttons.
    ButtonPanel,
}

/// When a navigation button is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PagerControlButtonVisibility {
    #[default]
    Visible,
    /// Invisible, keeping its space, on the page it would not leave.
    HiddenOnEdge,
    /// Takes no space.
    Hidden,
}

/// A WinUI 3 PagerControl: first, previous, next and last buttons around a
/// combo box, a number box or a row of page numbers. The application owns the
/// selected page.
#[derive(IntoElement)]
pub struct PagerControl {
    id: ElementId,
    display_mode: PagerControlDisplayMode,
    number_of_pages: i32,
    selected_index: usize,
    on_change: Option<ChangeHandler>,
    first: PagerControlButtonVisibility,
    previous: PagerControlButtonVisibility,
    next: PagerControlButtonVisibility,
    last: PagerControlButtonVisibility,
    prefix: SharedString,
    suffix: SharedString,
    always_show_first_last: bool,
    style: StyleRefinement,
}

impl PagerControl {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            display_mode: PagerControlDisplayMode::Auto,
            number_of_pages: 0,
            selected_index: 0,
            on_change: None,
            first: PagerControlButtonVisibility::Visible,
            previous: PagerControlButtonVisibility::Visible,
            next: PagerControlButtonVisibility::Visible,
            last: PagerControlButtonVisibility::Visible,
            prefix: SharedString::default(),
            suffix: SharedString::default(),
            always_show_first_last: true,
            style: StyleRefinement::default(),
        }
    }

    pub fn display_mode(mut self, mode: PagerControlDisplayMode) -> Self {
        self.display_mode = mode;
        self
    }

    /// -1 when the last page is not known.
    pub fn number_of_pages(mut self, pages: i32) -> Self {
        self.number_of_pages = pages;
        self
    }

    /// `SelectedPageIndex`, from zero.
    pub fn selected_index(mut self, index: usize) -> Self {
        self.selected_index = index;
        self
    }

    pub fn on_selected_index_change(mut self, handler: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }

    pub fn first_button_visibility(mut self, visibility: PagerControlButtonVisibility) -> Self {
        self.first = visibility;
        self
    }

    pub fn previous_button_visibility(mut self, visibility: PagerControlButtonVisibility) -> Self {
        self.previous = visibility;
        self
    }

    pub fn next_button_visibility(mut self, visibility: PagerControlButtonVisibility) -> Self {
        self.next = visibility;
        self
    }

    pub fn last_button_visibility(mut self, visibility: PagerControlButtonVisibility) -> Self {
        self.last = visibility;
        self
    }

    /// The text before the combo or number box, "Page" by default.
    pub fn prefix_text(mut self, text: impl Into<SharedString>) -> Self {
        self.prefix = text.into();
        self
    }

    /// The text between the box and the page count, "of" by default.
    pub fn suffix_text(mut self, text: impl Into<SharedString>) -> Self {
        self.suffix = text.into();
        self
    }

    /// `ButtonPanelAlwaysShowFirstLastPageIndex`.
    pub fn always_show_first_last(mut self, show: bool) -> Self {
        self.always_show_first_last = show;
        self
    }
}

impl Styled for PagerControl {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

struct Number {
    state: Entity<NumberBoxState>,
    pages: i32,
    // the page last written into the box
    synced: usize,
    _subscription: Subscription,
}

#[derive(Default)]
struct PagerState {
    number: Option<Number>,
    on_change: Option<ChangeHandler>,
    selected: usize,
    // the combo box keeps its selection when an unbounded pager passes its last entry
    combo: usize,
    panel: Option<Panel>,
}

/// An entry of the number panel. It keeps its identity as the numbers around it change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Entry {
    Page(i32),
    EllipsisBefore,
    EllipsisAfter,
}

struct Item {
    entry: Entry,
    x: Spring,
    shown: Spring,
    width: f32,
}

impl Item {
    /// Gone by halfway, so on a long jump the old numbers don't show through the new.
    fn opacity(&self, now: Instant) -> f32 {
        (self.shown.value(now) / SHOWN * 2. - 1.).clamp(0., 1.)
    }
}

/// The number panel in motion. WinUI swaps the numbers where they are and slides
/// only the underline; here each number glides to its new place.
struct Panel {
    items: Vec<Item>,
    selected: usize,
    underline: (Spring, Spring),
    width: Spring,
}

impl Panel {
    /// Sends everything to `places` (entry, left, width). Entries that come or go do
    /// so one step along the way the selection moved.
    fn arrange(&mut self, places: &[(Entry, f32, f32)], current: usize, selected: usize, animate: bool, now: Instant) {
        // a new layout of the same selection isn't a page change
        let animate = animate && selected != self.selected;
        let way = if selected > self.selected { 1. } else { -1. };
        self.selected = selected;
        let send = |spring: &mut Spring, to: f32| {
            if spring.to != to {
                *spring = if animate { spring.retarget(to, now) } else { Spring::at(to, now) };
            }
        };
        let step = |entry: Entry, width: f32| if matches!(entry, Entry::Page(_)) { way * (width + SPACING) } else { 0. };
        for item in &mut self.items {
            if !places.iter().any(|(entry, ..)| *entry == item.entry) && item.shown.to > 0. {
                send(&mut item.shown, 0.);
                let to = item.x.to - step(item.entry, item.width);
                send(&mut item.x, to);
            }
        }
        for &(entry, x, width) in places {
            let at = self.items.iter().position(|item| item.entry == entry).unwrap_or_else(|| {
                let from = x + step(entry, width);
                self.items.push(Item { entry, x: Spring::at(from, now), shown: Spring::at(0., now), width });
                self.items.len() - 1
            });
            let item = &mut self.items[at];
            item.width = width;
            send(&mut item.x, x);
            send(&mut item.shown, SHOWN);
        }
        self.items.retain(|item| item.shown.to > 0. || !item.shown.done(now));
        // the focus order
        self.items.sort_by(|a, b| a.x.to.total_cmp(&b.x.to));
        if let Some((_, x, width)) = places.get(current) {
            send(&mut self.underline.0, *x);
            send(&mut self.underline.1, *width);
        }
        send(&mut self.width, places.last().map_or(0., |(_, x, width)| x + width));
    }

    fn done(&self, now: Instant) -> bool {
        let still = [&self.underline.0, &self.underline.1, &self.width].iter().all(|s| s.done(now));
        still && self.items.iter().all(|item| item.x.done(now) && item.shown.done(now))
    }
}

/// UpdateNumberPanel: the page numbers to show (None is an ellipsis) and the
/// position of the selected one.
fn number_panel(pages: i32, selected: i32, first_last: bool) -> (Vec<Option<i32>>, usize) {
    let run = |from: i32, to: i32| (from..=to).map(Some);
    let mut items = Vec::new();
    let index = if pages < 0 {
        if selected < 3 {
            items.extend(run(1, 5));
            selected
        } else {
            items.extend([Some(1), None]);
            items.extend(run(selected, selected.saturating_add(2)));
            3
        }
    } else if pages < 8 {
        items.extend(run(1, pages));
        selected
    } else if selected < 4 {
        items.extend(run(1, 5));
        if first_last {
            items.extend([None, Some(pages)]);
        }
        selected
    } else if selected >= pages - 4 {
        if first_last {
            items.extend([Some(1), None]);
        }
        items.extend(run(pages - 4, pages));
        selected - pages + if first_last { 7 } else { 5 }
    } else {
        if first_last {
            items.extend([Some(1), None]);
        }
        items.extend(run(selected, selected + 2));
        if first_last {
            items.extend([None, Some(pages)]);
        }
        if first_last { 3 } else { 1 }
    };
    (items, index.max(0) as usize)
}

fn text_width(text: &SharedString, window: &mut Window, cx: &App) -> f32 {
    let run = gpui_kit::TextRun {
        len: text.len(),
        font: gpui_kit::font(cx.winui().font_family.clone()),
        color: Default::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let scale = window.scale_factor();
    let width = window.text_system().shape_line(text.clone(), px(14.), &[run], None).width.as_f32();
    (width * scale).ceil() / scale
}

/// `PagerControlPageNavigationButtonStyle`: a 40x40 glyph button.
fn nav_button(
    id: ElementId,
    glyph: &'static str,
    name: &'static str,
    disabled: bool,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let visual = VisualState::of(&id, window, cx);
    let state = visual.read(cx).common(disabled).name();
    let template = Template::get(styles::PAGER_CONTROL_PAGE_NAVIGATION_BUTTON_STYLE).expect("pager button template");
    let look = Look::new(template, &[state], None, cx);
    let button = base::Button::new(id)
        .disabled(disabled)
        .accessibility_label(name)
        .on_click(move |_, window, cx| on_click(window, cx))
        .flex_none()
        .w(px(40.))
        .h(px(40.))
        .rounded(look.px(CONTROL, "CornerRadius"))
        .text_color(look.color("Content", "Foreground"))
        .font_family(look.theme.symbol_font())
        .text_size(px(14.))
        .line_height(px(14.))
        .focus_visible({
            let ring = crate::button::focus_ring(cx);
            |s| s.shadow(ring)
        })
        .child(
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .rounded(look.px(CONTROL, "CornerRadius"))
                .bg(look.color("RootGrid", "Background"))
                .child(glyph),
        );
    let button = track_pointer(button, &visual);
    // a disabled button shows no tool tip
    button.when(!disabled, |b| b.tooltip(crate::tool_tip(name))).into_any_element()
}

impl RenderOnce for PagerControl {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = Arc::new(self.id.clone());
        let child = |name: SharedString| ElementId::NamedChild(id.clone(), name);
        let state = window.use_keyed_state(child("winui-pager".into()), cx, |_, _| PagerState::default());
        let pages = self.number_of_pages;
        // OnSelectedPageIndexChange's range; with no pages there is no upper bound
        let last_index = if pages > 0 { (pages - 1) as usize } else { usize::MAX };
        let selected = self.selected_index.min(last_index);
        let on_change = self.on_change.clone();
        state.update(cx, |s, _| {
            s.on_change = on_change.clone();
            s.selected = selected;
        });

        let mode = match self.display_mode {
            PagerControlDisplayMode::Auto if pages > -1 && pages < AUTO_COMBO_BOX_BELOW => PagerControlDisplayMode::ComboBox,
            PagerControlDisplayMode::Auto => PagerControlDisplayMode::NumberBox,
            mode => mode,
        };
        let select = move |index: usize, window: &mut Window, cx: &mut App| {
            if index != selected
                && let Some(on_change) = on_change.as_ref()
            {
                on_change(&index, window, cx);
            }
        };
        let select = Rc::new(select);

        // UpdateOnEdgeButtonVisualStates
        let at_start = selected == 0;
        let at_end = !at_start && pages > -1 && selected as i64 >= pages as i64 - 1;
        let on_last = pages > -1 && selected as i64 == pages as i64 - 1;
        let nav = |name: &'static str,
                       label: &'static str,
                       glyph: &'static str,
                       visibility: PagerControlButtonVisibility,
                       edge: bool,
                       disabled: bool,
                       target: usize,
                       window: &mut Window,
                       cx: &mut App| {
            match visibility {
                PagerControlButtonVisibility::Hidden => None,
                PagerControlButtonVisibility::HiddenOnEdge if edge => Some(div().flex_none().size(px(40.)).into_any_element()),
                _ => {
                    let select = select.clone();
                    let click = move |window: &mut Window, cx: &mut App| select(target, window, cx);
                    Some(nav_button(child(name.into()), glyph, label, disabled, click, window, cx))
                }
            }
        };
        let first = nav("first", "First page", "\u{e892}", self.first, at_start, at_start, 0, window, cx);
        let previous =
            nav("previous", "Previous page", "\u{e76b}", self.previous, at_start, at_start, selected.saturating_sub(1), window, cx);
        let next_target = selected.saturating_add(1).min(last_index);
        let next = nav("next", "Next page", "\u{e76c}", self.next, on_last, at_end, next_target, window, cx);
        // an unbounded pager has no last page
        let last_visibility = if pages > -1 { self.last } else { PagerControlButtonVisibility::Hidden };
        let last_target = (pages - 1).max(0) as usize;
        let last = nav("last", "Last page", "\u{e893}", last_visibility, on_last, at_end, last_target, window, cx);
        let has_buttons = first.is_some() || previous.is_some() || next.is_some() || last.is_some();

        let theme = cx.winui();
        let font = theme.font_family.clone();
        let symbols = theme.symbol_font();
        let indicator_fg = theme.color(keys::PAGER_CONTROL_SELECTION_INDICATOR_FOREGROUND);

        let text = |s: SharedString, left: f32, right: f32| div().flex_none().ml(px(left)).mr(px(right)).child(s);
        let prefix = if self.prefix.is_empty() { "Page".into() } else { self.prefix.clone() };
        let suffix = if self.suffix.is_empty() { "of".into() } else { self.suffix.clone() };

        let middle = if mode == PagerControlDisplayMode::ButtonPanel {
            let selected_page = i32::try_from(selected).unwrap_or(i32::MAX - 3);
            let (items, current) = number_panel(pages, selected_page, self.always_show_first_last);
            let mut x = 0.;
            let mut places = Vec::new();
            for (slot, item) in items.into_iter().enumerate() {
                let (entry, width) = match item {
                    Some(page) => {
                        let label: SharedString = page.to_string().into();
                        // the default button's padding and border around the number
                        let width = (text_width(&label, window, cx) + 24.).max(cx.winui().number(keys::PAGER_CONTROL_NUMBER_PANEL_BUTTON_WIDTH));
                        (Entry::Page(page), width)
                    }
                    None if slot < current => (Entry::EllipsisBefore, ELLIPSIS_SIZE),
                    None => (Entry::EllipsisAfter, ELLIPSIS_SIZE),
                };
                places.push((entry, x, width));
                x += width + SPACING;
            }

            let now = Instant::now();
            let animate = !cx.reduce_motion();
            let scale = window.scale_factor();
            let snap = move |v: f32| (v * scale).round() / scale;
            let (row, underline, width, moving) = state.update(cx, |s, _| {
                let panel = s.panel.get_or_insert_with(|| Panel {
                    items: Vec::new(),
                    selected,
                    underline: (Spring::at(0., now), Spring::at(0., now)),
                    width: Spring::at(0., now),
                });
                panel.arrange(&places, current, selected, animate, now);
                let row: Vec<_> = panel
                    .items
                    .iter()
                    .map(|i| (i.entry, i.x.value(now), i.width, i.opacity(now), i.shown.to > 0.))
                    .collect();
                (row, (panel.underline.0.value(now), panel.underline.1.value(now)), panel.width.value(now), !panel.done(now))
            });
            if moving {
                window.request_animation_frame();
            }
            let row = row.into_iter().map(|(entry, x, width, opacity, stays)| {
                let element = match entry {
                    Entry::Page(page) => {
                        let select = select.clone();
                        Button::new(child(format!("page-{page}").into()))
                            .template(styles::PAGER_CONTROL_NUMBER_PANEL_BUTTON_STYLE)
                            // the style sets none, and WinUI draws none
                            .override_part(None, CONTROL, "CornerRadius", Override::Number(0.))
                            .label(page.to_string())
                            .accessibility_label(format!("Page {page}"))
                            .w(px(width))
                            .min_h(px(20.))
                            .when(stays, |b| b.on_click(move |_, window, cx| select((page - 1).max(0) as usize, window, cx)))
                            .into_any_element()
                    }
                    Entry::EllipsisBefore | Entry::EllipsisAfter => div()
                        .size(px(ELLIPSIS_SIZE))
                        .flex()
                        .items_center()
                        .justify_center()
                        .font_family(symbols.clone())
                        .text_size(px(ELLIPSIS_SIZE))
                        .line_height(px(ELLIPSIS_SIZE))
                        .child(ELLIPSIS)
                        .into_any_element(),
                };
                div().absolute().top_0().h_full().left(px(snap(x))).flex().items_center().opacity(opacity).child(element)
            });
            div()
                .relative()
                .flex_none()
                .w(px(snap(width)))
                .h(px(if has_buttons { 40. } else { 32. }))
                .children(row)
                .child(div().absolute().bottom_0().left(px(underline.0)).w(px(underline.1)).h(px(2.)).rounded(px(1.)).bg(indicator_fg))
        } else {
            state.update(cx, |s, _| s.panel = None);
            let picker = if mode == PagerControlDisplayMode::ComboBox {
                let count = if pages > -1 { pages } else { INFINITE_COMBO_ITEMS };
                let shown = state.update(cx, |s, _| {
                    if (selected as i64) < count as i64 {
                        s.combo = selected;
                    }
                    s.combo
                });
                let select = select.clone();
                ComboBox::new(child("combo".into()))
                    .items((1..=count).map(|i| i.to_string()))
                    .selected_index((count > 0).then_some(shown))
                    .on_change(move |i: &usize, window, cx| select(*i, window, cx))
                    .into_any_element()
            } else {
                let number = number_state(&state, pages, selected, window, cx);
                // WinUI's box is TextControlThemeMinWidth wide until its text needs more
                let label: SharedString = (selected.saturating_add(1)).to_string().into();
                let min = cx.winui().number(keys::TEXT_CONTROL_THEME_MIN_WIDTH);
                let width = (text_width(&label, window, cx) + 18.).max(min);
                NumberBox::new(child("number".into()), &number).hide_spin_buttons().min_w(px(0.)).w(px(width)).into_any_element()
            };
            div()
                .flex()
                .flex_none()
                .items_center()
                .child(text(prefix, 5., 5.))
                .child(picker)
                .when(pages > -1, |d| d.child(text(suffix, 5., 0.)).child(text(pages.to_string().into(), 5., 5.)))
        };

        let mut root = div()
            .id(self.id.clone())
            .flex()
            .items_center()
            .justify_center()
            .font_family(font)
            .text_size(px(14.))
            .line_height(px(19.))
            // OnRootGridKeyDown: Left and Right move the focus along
            .on_key_down(|event, window, cx| match event.keystroke.key.as_str() {
                "left" => window.focus_prev(cx),
                "right" => window.focus_next(cx),
                _ => {}
            })
            .children(first)
            .children(previous)
            .child(middle)
            .children(next)
            .children(last);
        root.style().refine(&self.style);
        root
    }
}

/// The number box's state, remade when the page count changes its range and
/// rewritten when the selected page changes.
fn number_state(state: &Entity<PagerState>, pages: i32, selected: usize, window: &mut Window, cx: &mut App) -> Entity<NumberBoxState> {
    let value = selected as f64 + 1.;
    let current = state.read(cx).number.as_ref().filter(|n| n.pages == pages).map(|n| (n.state.clone(), n.synced));
    if let Some((number, synced)) = current {
        if synced != selected {
            state.update(cx, |s, _| {
                if let Some(n) = s.number.as_mut() {
                    n.synced = selected;
                }
            });
            number.update(cx, |n, cx| n.set_value(value, window, cx));
        }
        return number;
    }
    let max = if pages > -1 { (pages as f64).max(1.) } else { f64::INFINITY };
    let number = cx.new(|cx| {
        let number = NumberBoxState::new(window, cx).range(1., max).small_change(1.).large_change(5.);
        number.with_value(value, window, cx)
    });
    state.update(cx, |s, cx| {
        let subscription = cx.subscribe_in(&number, window, |_, number, event: &NumberBoxChanged, window, cx| {
            let (value, number, pager) = (event.0, number.clone(), cx.entity());
            window.defer(cx, move |window, cx| {
                let (selected, on_change) = {
                    let s = pager.read(cx);
                    (s.selected, s.on_change.clone())
                };
                // an emptied box goes back to the current page
                if value.is_nan() {
                    number.update(cx, |n, cx| n.set_value(selected as f64 + 1., window, cx));
                    return;
                }
                let index = (value as usize).saturating_sub(1);
                if index != selected
                    && let Some(on_change) = on_change
                {
                    on_change(&index, window, cx);
                }
            });
        });
        s.number = Some(Number { state: number.clone(), pages, synced: selected, _subscription: subscription });
    });
    number
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn places(pages: i32, selected: i32) -> (Vec<(Entry, f32, f32)>, usize) {
        let (items, current) = number_panel(pages, selected, true);
        let entry = |(i, item): (usize, Option<i32>)| match item {
            Some(page) => Entry::Page(page),
            None if i < current => Entry::EllipsisBefore,
            None => Entry::EllipsisAfter,
        };
        let places = items.into_iter().enumerate().map(entry).enumerate();
        (places.map(|(i, entry)| (entry, i as f32 * 45., 40.)).collect(), current)
    }

    fn panel(now: Instant) -> Panel {
        let at = Spring::at(0., now);
        let mut panel = Panel { items: Vec::new(), selected: 5, underline: (at, at), width: at };
        let (places, current) = places(20, 5);
        panel.arrange(&places, current, 5, true, now);
        panel
    }

    fn find(panel: &Panel, page: i32) -> &Item {
        panel.items.iter().find(|item| item.entry == Entry::Page(page)).unwrap()
    }

    #[test]
    fn the_numbers_glide_under_the_underline() {
        let now = Instant::now();
        let mut panel = panel(now);
        assert!(panel.done(now));
        let (from, underline) = (find(&panel, 7).x.to, panel.underline.0.to);
        let (next, current) = places(20, 6);
        panel.arrange(&next, current, 6, true, now);
        assert_eq!(find(&panel, 7).x.value(now), from);
        assert_eq!(find(&panel, 7).x.to, underline);
        assert_eq!(panel.underline.0.to, underline);
        assert_eq!(find(&panel, 8).shown.value(now), 0.);
        assert_eq!(find(&panel, 5).shown.to, 0.);
        let later = now + Duration::from_secs(1);
        panel.arrange(&next, current, 6, true, later);
        assert!(panel.done(later) && panel.items.len() == next.len());
    }

    #[test]
    fn a_number_called_back_returns_from_where_it_is() {
        let now = Instant::now();
        let mut panel = panel(now);
        let (next, current) = places(20, 6);
        panel.arrange(&next, current, 6, true, now);
        let mid = now + Duration::from_millis(80);
        let x = find(&panel, 5).x.value(mid);
        let (back, current) = places(20, 5);
        panel.arrange(&back, current, 5, true, mid);
        assert!((find(&panel, 5).x.value(mid) - x).abs() < 0.01);
        assert_eq!(find(&panel, 5).shown.to, SHOWN);
        assert_eq!(panel.items.iter().filter(|i| i.entry == Entry::Page(5)).count(), 1);
    }
}
