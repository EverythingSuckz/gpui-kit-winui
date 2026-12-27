//! What the pointer and the keyboard do to a TableView.

use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, AppContext as _, DispatchPhase, Entity, Focusable as _, HitboxBehavior, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, TouchPhase, Window, canvas, px,
};

use super::draw::{self, Layout};
use super::shape::Row;
use super::state::{Cursor, Editing, MenuTarget, Resize, TableViewState};
use super::{Cell, TableView, TableViewColumn, TableViewTarget, columns};
use crate::list_view::SelectionMode;
use crate::menu_flyout::MenuFlyout;
use crate::text_box::TextBox;
use crate::tokens::keys;
use crate::touch::on_touch_drag;
use crate::{ActiveWinUiTheme as _, flyout};
use crate::zoom::{Div, div};

type State = Entity<TableViewState>;

// ResizeGripper: c_defaultKeyboardIncrement, four times that with Shift
const KEY_STEP: f32 = 8.;
const KEY_LEAP: f32 = 32.;
// TableView::ScrollBodyHorizontallyInternal
const SCROLL_STEP: f32 = 48.;

impl<T: 'static> TableView<T> {
    pub(super) fn select(&self, state: &State, key: Option<SharedString>, window: &mut Window, cx: &mut App) {
        if self.mode == SelectionMode::None || state.read(cx).selected == key {
            return;
        }
        state.update(cx, |s, cx| {
            s.selected = key.clone();
            cx.notify();
        });
        if let Some(handler) = &self.on_selection_change {
            handler(key.as_ref(), window, cx);
        }
    }

    fn toggle_sort(&self, state: &State, column: &TableViewColumn<T>, window: &mut Window, cx: &mut App) {
        if !self.sortable(column) {
            return;
        }
        let next = column.sort_cycle.next(state.read(cx).direction_of(&column.id));
        state.update(cx, |s, cx| match next {
            Some(direction) => s.sort_by(column.id.clone(), direction, cx),
            None => s.clear_sort(cx),
        });
        if let Some(handler) = &self.on_sorted {
            handler(next.map(|direction| (&column.id, direction)), window, cx);
        }
    }

    pub(super) fn menu_for(&self, target: &MenuTarget) -> Option<MenuFlyout> {
        let menu = self.context_flyout.as_ref()?;
        match target {
            MenuTarget::Cell(key, column) => menu(TableViewTarget::Cell { item: self.find(key)?, column }),
            MenuTarget::Row(key) => menu(TableViewTarget::Row { item: self.find(key)? }),
            MenuTarget::Header(column) => menu(TableViewTarget::Header { column }),
            MenuTarget::Table => menu(TableViewTarget::Table),
        }
    }

    fn begin_edit(&self, state: &State, key: &SharedString, column: &SharedString, window: &mut Window, cx: &mut App) {
        let Some(column) = self.column_named(column).filter(|c| self.editable(c)) else { return };
        let (Some(item), Cell::Text(text)) = (self.find(key), &column.cell) else { return };
        if state.read(cx).editing.is_some() && !self.commit_edit(state, window, cx) {
            return;
        }
        let text = text(item);
        let input = cx.new(|cx| {
            let mut input = TextBox::state(window, cx);
            input.set_value(text, window, cx);
            input.select_all(window, cx);
            input
        });
        input.read(cx).focus_handle(cx).focus(window, cx);
        state.update(cx, |s, cx| {
            s.editing = Some(Editing { key: key.clone(), column: column.id.clone(), input, had_focus: false });
            s.cursor = Cursor::Cell(key.clone(), column.id.clone());
            s.reveal = true;
            cx.notify();
        });
        self.report_editing(true, window, cx);
    }

    /// Stores the edited text. False if the column won't have it, and the box stays open.
    fn commit_edit(&self, state: &State, window: &mut Window, cx: &mut App) -> bool {
        let Some((key, column, input)) = state.read(cx).editing.as_ref().map(|e| (e.key.clone(), e.column.clone(), e.input.clone())) else {
            return true;
        };
        let text = input.read(cx).value();
        let stored = match (self.find(&key), self.column_named(&column).and_then(|c| c.commit.clone())) {
            (Some(item), Some(commit)) => commit(item, &text, window, cx),
            _ => true,
        };
        if stored {
            self.end_edit(state, window, cx);
        } else {
            input.read(cx).focus_handle(cx).focus(window, cx);
            state.update(cx, |s, _| {
                if let Some(editing) = &mut s.editing {
                    editing.had_focus = false;
                }
            });
        }
        stored
    }

    fn end_edit(&self, state: &State, window: &mut Window, cx: &mut App) {
        let Some(editing) = state.update(cx, |s, cx| {
            cx.notify();
            s.editing.take()
        }) else {
            return;
        };
        if editing.input.read(cx).focus_handle(cx).is_focused(window) {
            state.read(cx).focus.clone().focus(window, cx);
        }
        self.report_editing(false, window, cx);
    }

    fn report_editing(&self, editing: bool, window: &mut Window, cx: &mut App) {
        if let Some(handler) = &self.on_editing {
            handler(&editing, window, cx);
        }
    }
}

/// Commits the edit when its text box has lost the focus.
pub(super) fn settle_edit<T: 'static>(table: &Rc<TableView<T>>, state: &State, window: &mut Window, cx: &mut App) {
    let Some(editing) = &state.read(cx).editing else { return };
    let focused = editing.input.read(cx).focus_handle(cx).is_focused(window);
    if focused && !editing.had_focus {
        state.update(cx, |s, _| {
            if let Some(editing) = &mut s.editing {
                editing.had_focus = true;
            }
        });
    }
    let (left, void) = (editing_left(state, focused, cx), table.read_only);
    if left || void {
        let (table, state) = (table.clone(), state.clone());
        window.defer(cx, move |window, cx| {
            if void {
                table.end_edit(&state, window, cx);
            } else {
                table.commit_edit(&state, window, cx);
            }
        });
    }
}

fn editing_left(state: &State, focused: bool, cx: &App) -> bool {
    !focused && state.read(cx).editing.as_ref().is_some_and(|e| e.had_focus)
}

pub(super) fn editor_events<T: 'static>(editor: Div, layout: &Layout<T>) -> Div {
    let (table, state) = (layout.table.clone(), layout.state.clone());
    editor
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .capture_key_down(move |event, window, cx| {
            match event.keystroke.key.as_str() {
                "enter" | "tab" => {
                    table.commit_edit(&state, window, cx);
                }
                "escape" => table.end_edit(&state, window, cx),
                _ => return,
            }
            cx.stop_propagation();
            window.prevent_default();
        })
}

pub(super) fn open_menu<T: 'static>(
    table: &TableView<T>,
    state: &State,
    target: MenuTarget,
    at: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    if state.read(cx).editing.is_some() || table.menu_for(&target).is_none() {
        return;
    }
    cx.stop_propagation();
    state.update(cx, |s, cx| {
        s.menu = Some(target);
        // the popup's state is keyed by where it's drawn, so it opens from there
        s.menu_at = Some(at);
        cx.notify();
    });
    window.refresh();
}

pub(super) fn header_events<T: 'static>(cell: Stateful<Div>, layout: &Layout<T>, column: &TableViewColumn<T>) -> Stateful<Div> {
    let id = column.id.clone();
    let (table, state) = (layout.table.clone(), layout.state.clone());
    let (menu_id, menu_table, menu_state) = (id.clone(), table.clone(), state.clone());
    cell.on_click(move |_, window, cx| {
        let Some(column) = table.column_named(&id) else { return };
        state.update(cx, |s, _| s.cursor = Cursor::Header(id.clone()));
        table.toggle_sort(&state, column, window, cx);
    })
    .on_mouse_down(MouseButton::Right, move |event, window, cx| {
        open_menu(&menu_table, &menu_state, MenuTarget::Header(menu_id.clone()), event.position, window, cx);
    })
}

/// The strip at a header's right edge that resizes its column, or fits it to its content on a double click.
pub(super) fn gripper<T: 'static>(layout: &Layout<T>, i: usize, cx: &App) -> Option<AnyElement> {
    let id = layout.table.columns[layout.shown[i]].id.clone();
    if !layout.table.can_resize || !layout.tracks[i].resizable || columns::is_pinned(&layout.tracks, i) {
        return None;
    }
    let widths: Vec<f32> = layout.edges.windows(2).map(|e| e[1] - e[0]).collect();
    let bounds = columns::resize_bounds(&layout.tracks, i, &widths, layout.width);
    let stars = (0..=i)
        .filter(|&s| matches!(layout.tracks[s].width, columns::TableViewColumnWidth::Star(_)) && layout.tracks[s].resizable)
        .map(|s| (layout.table.columns[layout.shown[s]].id.clone(), widths[s]))
        .collect::<Vec<_>>();
    let state = layout.state.clone();
    let from = widths[i];
    let dragged = state.read(cx).resize.as_ref().is_some_and(|r| r.column == id);
    let t = cx.winui();
    let line = t.color(keys::RESIZE_GRIPPER_SEPARATOR_BRUSH);
    let finger = canvas(|bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal), {
        let (state, id, stars) = (state.clone(), id.clone(), stars.clone());
        move |_, hitbox, window, _| {
            on_touch_drag(&hitbox, window, move |phase, position, _, cx| {
                state.update(cx, |s, cx| {
                    match phase {
                        TouchPhase::Started => s.resize = Some(resize_from(position.x, &id, from, bounds, &stars, s)),
                        _ if s.resize.as_ref().is_none_or(|r| r.column != id) => return false,
                        TouchPhase::Moved => s.resize_to(position.x),
                        _ => s.resize = None,
                    }
                    cx.notify();
                    true
                })
            })
        }
    })
    .absolute()
    .inset_0();
    let gripper = div()
        .absolute()
        .top_0()
        .bottom_0()
        .right_0()
        .w(px(t.number(keys::TABLE_VIEW_RESIZE_GRIPPER_WIDTH)))
        .child(finger)
        .cursor_col_resize()
        .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, window, cx| {
            cx.stop_propagation();
            state.update(cx, |s, cx| {
                if event.click_count == 2 {
                    s.resize = None;
                    s.widths.extend(stars.iter().cloned());
                    s.fit = Some(id.clone());
                } else {
                    s.resize = Some(resize_from(event.position.x, &id, from, bounds, &stars, s));
                }
                cx.notify();
            });
            window.refresh();
        });
    let gripper = if dragged { gripper.child(div().absolute().top_0().bottom_0().right_0().w(px(1.)).bg(line)) } else { gripper };
    Some(gripper.into_any_element())
}

fn resize_from(
    start: Pixels,
    column: &SharedString,
    from: f32,
    bounds: (f32, f32),
    stars: &[(SharedString, f32)],
    s: &TableViewState,
) -> Resize {
    Resize { column: column.clone(), start, from, bounds, stars: stars.to_vec(), before: s.widths.clone() }
}

/// Follows a header edge being dragged, wherever the pointer goes.
pub(super) fn track_resize(state: &State) -> impl IntoElement + use<> {
    let state = state.clone();
    canvas(
        |_, _, _| (),
        move |_, _, window, cx| {
            if state.read(cx).resize.is_none() {
                return;
            }
            let moved = state.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture {
                    moved.update(cx, |s, cx| {
                        s.resize_to(event.position.x);
                        cx.notify();
                    });
                }
            });
            let released = state.clone();
            window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture {
                    released.update(cx, |s, cx| {
                        s.resize = None;
                        cx.notify();
                    });
                }
            });
        },
    )
    .absolute()
    .size_0()
}

pub(super) fn group_events<T: 'static>(header: Stateful<Div>, layout: &Rc<Layout<T>>, ix: usize) -> Stateful<Div> {
    let state = layout.state.clone();
    header.on_click(move |_, _, cx| toggle_row(&state, ix, cx))
}

fn toggle_row(state: &State, ix: usize, cx: &mut App) {
    state.update(cx, |s, cx| {
        if let Some(row) = s.rows.get(ix).cloned() {
            s.cursor = Cursor::Row(row.key.clone());
            s.set_expanded(&row, !row.expanded, cx);
        }
    });
}

pub(super) fn expander_events<T: 'static>(gutter: Div, layout: &Rc<Layout<T>>, ix: usize) -> Div {
    let state = layout.state.clone();
    gutter.on_mouse_down(MouseButton::Left, move |_, _, cx| {
        cx.stop_propagation();
        toggle_row(&state, ix, cx);
    })
}

pub(super) fn row_events<T: 'static>(row: Stateful<Div>, layout: &Rc<Layout<T>>, ix: usize) -> Stateful<Div> {
    let Some(key) = layout.state_key(ix) else { return row };
    let (down, down_key) = (layout.clone(), key.clone());
    let (menu, menu_key) = (layout.clone(), key.clone());
    let (table, state) = (layout.table.clone(), layout.state.clone());
    row.on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, window, cx| {
        let column = down.under(event.position, cx).filter(|c| down.table.editable(c)).map(|c| c.id.clone());
        down.state.update(cx, |s, _| {
            s.cursor = match &column {
                Some(column) => Cursor::Cell(down_key.clone(), column.clone()),
                None => Cursor::Row(down_key.clone()),
            }
        });
        if let Some(column) = column.filter(|_| event.click_count == 2) {
            // after this press has given the table the focus
            let (table, state, key) = (down.table.clone(), down.state.clone(), down_key.clone());
            window.defer(cx, move |window, cx| table.begin_edit(&state, &key, &column, window, cx));
        }
    })
    .on_mouse_down(MouseButton::Right, move |event, window, cx| {
        let target = match menu.under(event.position, cx) {
            Some(column) => MenuTarget::Cell(menu_key.clone(), column.id.clone()),
            None => MenuTarget::Row(menu_key.clone()),
        };
        menu.state.update(cx, |s, _| s.cursor = Cursor::Row(menu_key.clone()));
        open_menu(&menu.table, &menu.state, target, event.position, window, cx);
    })
    .on_click(move |event, window, cx| {
        let clear = event.modifiers().control && state.read(cx).selected.as_ref() == Some(&key);
        table.select(&state, (!clear).then(|| key.clone()), window, cx);
    })
}

impl<T: 'static> Layout<T> {
    fn state_key(&self, ix: usize) -> Option<SharedString> {
        self.row_at(ix).map(|row| row.key.clone())
    }

    fn under(&self, at: Point<Pixels>, cx: &App) -> Option<&TableViewColumn<T>> {
        let s = self.state.read(cx);
        self.column_at(draw::from_left(s, at.x), -s.scroll.offset().x.as_f32())
    }
}

/// Opens a menu asked for since the last frame, now that its popup's state is in reach.
pub(super) fn open_asked<T: 'static>(table: &TableView<T>, state: &State, window: &mut Window, cx: &mut App) {
    if let Some(at) = state.update(cx, |s, _| s.menu_at.take()) {
        let popup = flyout::state(&table.child_id("context"), window, cx);
        window.defer(cx, move |window, cx| flyout::open_at(&popup, at, window, cx));
    }
}

pub(super) fn listen<T: 'static>(root: Stateful<Div>, table: &Rc<TableView<T>>, state: &State) -> Stateful<Div> {
    let (table, state) = (table.clone(), state.clone());
    root.on_key_down(move |event, window, cx| {
        if state.read(cx).editing.is_none() && state.read(cx).focus.is_focused(window) && key(&table, &state, event, window, cx) {
            cx.stop_propagation();
            window.refresh();
        }
    })
}

/// Handles a key as `TableView_Keyboard.cpp` does; false leaves it to the page.
fn key<T: 'static>(table: &TableView<T>, state: &State, event: &KeyDownEvent, window: &mut Window, cx: &mut App) -> bool {
    let stroke = &event.keystroke;
    let name = stroke.key.as_str();
    if name == "escape" {
        return state.update(cx, |s, cx| {
            cx.notify();
            s.resize.take().map(|resize| s.widths = resize.before).is_some()
        });
    }
    if name == "menu" || (name == "f10" && stroke.modifiers.shift) {
        return key_menu(table, state, window, cx);
    }
    let cursor = state.read(cx).cursor.clone();
    match &cursor {
        Cursor::Header(column) => header_key(table, state, column, event, window, cx),
        Cursor::Cell(row, column) => {
            cell_key(table, state, row, column, event, window, cx) || row_key(table, state, event, window, cx)
        }
        Cursor::Row(row) => {
            let row = state.read(cx).row_index(row).map(|i| state.read(cx).rows[i].clone());
            row.is_some_and(|row| nested_key(table, state, &row, event, window, cx)) || row_key(table, state, event, window, cx)
        }
        Cursor::None => row_key(table, state, event, window, cx),
    }
}

fn key_menu<T: 'static>(table: &TableView<T>, state: &State, window: &mut Window, cx: &mut App) -> bool {
    let s = state.read(cx);
    let view = s.scroll.bounds();
    let left = |id: &SharedString| s.laid.iter().find(|(column, ..)| column == id).map_or(0., |(_, left, _)| *left);
    let below = |key: &SharedString| s.row_index(key).map_or(px(0.), |i| px(s.tops[i + 1]) + s.scroll.offset().y);
    let (target, x, y) = match s.cursor.clone() {
        Cursor::None => (MenuTarget::Table, px(0.), px(0.)),
        Cursor::Header(column) => (MenuTarget::Header(column.clone()), px(left(&column)) + s.scroll.offset().x, px(0.)),
        Cursor::Row(key) => {
            let y = below(&key);
            (MenuTarget::Row(key), px(0.), y)
        }
        Cursor::Cell(key, column) => {
            let (x, y) = (px(left(&column)) + s.scroll.offset().x, below(&key));
            (MenuTarget::Cell(key, column), x, y)
        }
    };
    let at = view.origin + gpui_kit::point(x.max(px(0.)), y);
    open_menu(table, state, target, at, window, cx);
    true
}

fn go(state: &State, cursor: Cursor, cx: &mut App) {
    state.update(cx, |s, cx| {
        s.cursor = cursor;
        s.reveal = true;
        cx.notify();
    });
}

fn header_key<T: 'static>(
    table: &TableView<T>,
    state: &State,
    column: &SharedString,
    event: &KeyDownEvent,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let modifiers = event.keystroke.modifiers;
    let s = state.read(cx);
    let count = s.laid.len();
    let Some(at) = s.laid.iter().position(|(id, ..)| id == column) else { return false };
    let width = s.laid[at].2;
    let to = |i: usize| Cursor::Header(s.laid[i].0.clone());
    let next = match event.keystroke.key.as_str() {
        side @ ("left" | "right") if modifiers.alt => {
            let Some(column) = table.column_named(column).filter(|c| table.can_resize && c.can_resize && !c.frozen) else { return false };
            let step = if modifiers.shift { KEY_LEAP } else { KEY_STEP };
            let width = (width + if side == "left" { -step } else { step }).clamp(column.min_width, column.max_width.max(column.min_width));
            state.update(cx, |s, cx| {
                s.widths.insert(column.id.clone(), width);
                cx.notify();
            });
            return true;
        }
        _ if modifiers.alt || modifiers.control => return false,
        "left" => to(at.saturating_sub(1)),
        "right" => to((at + 1).min(count - 1)),
        "home" => to(0),
        "end" => to(count - 1),
        "down" => match s.rows.first() {
            Some(row) => Cursor::Row(row.key.clone()),
            None => return true,
        },
        "enter" | "space" => {
            if let Some(column) = table.column_named(column) {
                table.toggle_sort(state, column, window, cx);
            }
            return true;
        }
        _ => return false,
    };
    let entered = match &next {
        Cursor::Row(key) => Some(key.clone()),
        _ => None,
    };
    go(state, next, cx);
    if let Some(key) = entered {
        follow(table, state, &key, window, cx);
    }
    true
}

/// Left, Right and `*` on a group or a nested row.
fn nested_key<T: 'static>(table: &TableView<T>, state: &State, row: &Row, event: &KeyDownEvent, window: &mut Window, cx: &mut App) -> bool {
    let modifiers = event.keystroke.modifiers;
    if modifiers.alt || modifiers.control {
        return false;
    }
    let toggle = |expanded: bool, cx: &mut App| state.update(cx, |s, cx| s.set_expanded(row, expanded, cx));
    if event.keystroke.key_char.as_deref() == Some("*") || event.keystroke.key == "*" {
        if !row.expandable {
            return false;
        }
        let below = descendants(table, &row.key);
        state.update(cx, |s, cx| {
            for key in &below {
                s.open_rows.set(key, true);
            }
            s.set_expanded(row, true, cx);
        });
        return true;
    }
    match event.keystroke.key.as_str() {
        "right" if row.expandable && !row.expanded => toggle(true, cx),
        "left" if row.expandable && row.expanded => toggle(false, cx),
        "left" if row.parent.is_some() && (row.level() > 1 || row.item().is_some()) => {
            let parent = row.parent.map(|i| state.read(cx).rows[i].key.clone());
            if let Some(key) = parent {
                go(state, Cursor::Row(key.clone()), cx);
                follow(table, state, &key, window, cx);
            }
        }
        "left" => scroll_by(state, -SCROLL_STEP, cx),
        "right" if row.item().is_some() => {
            // into the row's cells, if there are any to work with
            match next_editable(table, state, None, 1, cx) {
                Some(column) => go(state, Cursor::Cell(row.key.clone(), column), cx),
                None => scroll_by(state, SCROLL_STEP, cx),
            }
        }
        "enter" | "space" if row.item().is_none() => toggle(!row.expanded, cx),
        _ => return false,
    }
    true
}

fn descendants<T: 'static>(table: &TableView<T>, key: &SharedString) -> std::collections::HashSet<SharedString> {
    let mut found = std::collections::HashSet::from([key.clone()]);
    let Some(parent) = &table.parent else { return found };
    let links: Vec<(SharedString, SharedString)> = table.items.iter().filter_map(|item| Some(((table.key)(item), parent(item)?))).collect();
    loop {
        let before = found.len();
        for (item, parent) in &links {
            if found.contains(parent) {
                found.insert(item.clone());
            }
        }
        if found.len() == before {
            return found;
        }
    }
}

/// The shown column that can be edited, `step` ways from `from`.
fn next_editable<T: 'static>(table: &TableView<T>, state: &State, from: Option<&SharedString>, step: isize, cx: &App) -> Option<SharedString> {
    let laid = &state.read(cx).laid;
    let mut at = match from {
        Some(from) => laid.iter().position(|(id, ..)| id == from)? as isize + step,
        None => 0,
    };
    while let Some((id, ..)) = usize::try_from(at).ok().and_then(|i| laid.get(i)) {
        if table.column_named(id).is_some_and(|c| table.editable(c)) {
            return Some(id.clone());
        }
        at += step;
    }
    None
}

fn scroll_by(state: &State, by: f32, cx: &mut App) {
    let handle = state.read(cx).scroll.clone();
    let offset = handle.offset();
    let x = (offset.x - px(by)).clamp(-handle.max_offset().x, px(0.));
    handle.set_offset(gpui_kit::point(x, offset.y));
}

fn cell_key<T: 'static>(
    table: &TableView<T>,
    state: &State,
    row: &SharedString,
    column: &SharedString,
    event: &KeyDownEvent,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let modifiers = event.keystroke.modifiers;
    if modifiers.alt || modifiers.control {
        return false;
    }
    match event.keystroke.key.as_str() {
        "left" => match next_editable(table, state, Some(column), -1, cx) {
            Some(column) => go(state, Cursor::Cell(row.clone(), column), cx),
            None => go(state, Cursor::Row(row.clone()), cx),
        },
        "right" => match next_editable(table, state, Some(column), 1, cx) {
            Some(column) => go(state, Cursor::Cell(row.clone(), column), cx),
            None => scroll_by(state, SCROLL_STEP, cx),
        },
        "f2" | "enter" => table.begin_edit(state, row, column, window, cx),
        "escape" => go(state, Cursor::Row(row.clone()), cx),
        _ => return false,
    }
    true
}

/// Selection follows the keyboard, but never onto a group's header.
fn follow<T: 'static>(table: &TableView<T>, state: &State, key: &SharedString, window: &mut Window, cx: &mut App) {
    let s = state.read(cx);
    if s.row_index(key).is_some_and(|i| s.rows[i].item().is_some()) {
        table.select(state, Some(key.clone()), window, cx);
    }
}

fn row_key<T: 'static>(table: &TableView<T>, state: &State, event: &KeyDownEvent, window: &mut Window, cx: &mut App) -> bool {
    let modifiers = event.keystroke.modifiers;
    let s = state.read(cx);
    if s.rows.is_empty() || modifiers.alt {
        return false;
    }
    let (current, column) = match &s.cursor {
        Cursor::Row(key) => (Some(key), None),
        Cursor::Cell(key, column) => (Some(key), Some(column.clone())),
        _ => (None, None),
    };
    let at = current.and_then(|key| s.row_index(key));
    let last = s.rows.len() - 1;
    let start = at.or_else(|| s.selected.as_ref().and_then(|key| s.row_index(key)));
    let next = match (event.keystroke.key.as_str(), start) {
        ("up", Some(0)) if table.headers && !s.laid.is_empty() => {
            let column = column.unwrap_or_else(|| s.laid[0].0.clone());
            go(state, Cursor::Header(column), cx);
            return true;
        }
        ("up", Some(at)) => at.saturating_sub(1),
        ("down", Some(at)) => (at + 1).min(last),
        ("pageup", Some(at)) => at.saturating_sub(s.page),
        ("pagedown", at) => (at.unwrap_or(0) + s.page).min(last),
        ("up" | "down" | "home" | "pageup", _) => 0,
        ("end", _) => last,
        ("f2", Some(at)) => {
            let key = s.rows[at].key.clone();
            if let Some(column) = next_editable(table, state, None, 1, cx) {
                table.begin_edit(state, &key, &column, window, cx);
            }
            return true;
        }
        ("space", Some(at)) if s.rows[at].item().is_some() => {
            let key = s.rows[at].key.clone();
            let clear = modifiers.control && s.selected.as_ref() == Some(&key);
            table.select(state, (!clear).then_some(key), window, cx);
            return true;
        }
        _ => return false,
    };
    let key = s.rows[next].key.clone();
    let cursor = match column.filter(|_| s.rows[next].item().is_some()) {
        Some(column) => Cursor::Cell(key.clone(), column),
        None => Cursor::Row(key.clone()),
    };
    go(state, cursor, cx);
    if !modifiers.control {
        follow(table, state, &key, window, cx);
    }
    true
}
